"""YeahMel's store: Stripe Checkout for music and beats, digital downloads
after payment, support payments, and the ZEAL early-access list.

Pages on yeahmel.com post plain HTML forms here; nothing on those pages needs
JavaScript or a cross-site request. Prices live in CATALOG below, never in the
form, so a buyer can't change what they pay.

- POST /api/store/checkout   item=<id>                 -> 303 to Stripe Checkout
- POST /api/store/support    amount=<dollars>, monthly -> 303 to Stripe Checkout
- GET  /store/thanks?session_id=...                    -> thank-you page with downloads
- GET  /api/store/download?session_id=...&file=...     -> the file, if that order is paid
- POST /api/zeal/join        name, email, heard        -> 303 back to /zeal
- POST /api/cheatcodes/join  email                     -> 303 back to the CHEATCODES page

Settings (environment): STRIPE_SECRET_KEY (from Secret Manager), MEDIA_BUCKET
(the private bucket; files for item <id> are the objects under store/<id>/,
and sign-ups are written under signups/<list>/), SITE_URL (default
https://www.yeahmel.com), APP_URL (default https://app.yeahmel.com) and
CHEATCODES_URL (default https://beats.yeahmel.com/cheatcodes.html).

Stripe and Cloud Storage are called over their REST APIs with the standard
library, so the container needs no extra packages. On Cloud Run the storage
calls use the service's own identity from the metadata server.
"""

from __future__ import annotations

import html
import json
import os
import re
import secrets
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass

from fastapi import APIRouter, Request
from fastapi.responses import HTMLResponse, JSONResponse, RedirectResponse, StreamingResponse

router = APIRouter()

SITE_URL = os.environ.get("SITE_URL", "https://www.yeahmel.com").rstrip("/")
APP_URL = os.environ.get("APP_URL", "https://app.yeahmel.com").rstrip("/")
CHEATCODES_URL = os.environ.get("CHEATCODES_URL", "https://beats.yeahmel.com/cheatcodes.html")


@dataclass(frozen=True)
class Item:
    name: str
    cents: int
    kind: str  # shown on the receipt and thank-you page
    back: str  # where "cancel" returns to on yeahmel.com
    folders: tuple[str, ...]  # what the buyer gets: folders under store/ in the media bucket
    license: str = ""  # anchor on yeahmel.com/licenses, for beat leases


# Beat leases, as on yeahmel.com/licenses (keep the two in step). Each beat's
# files sit in store/<beat>/mp3/, store/<beat>/wav/ and store/<beat>/stems/;
# a lease includes the folders listed for it.
LEASES = {
    "mp3": ("MP3 Lease", 3000, ("mp3",)),
    "wav": ("WAV Lease", 5000, ("wav", "mp3")),
    "trackout": ("Trackout Lease", 10000, ("wav", "mp3", "stems")),
    "premium": ("Premium Lease (Unlimited)", 25000, ("wav", "mp3", "stems")),
}
BEATS = {"letsgo": "!LETSGO", "mrclean": "!MRCLEAN", "outer": "!OUTER", "step-right-here": "!STEP RIGHT HERE", "cmon": "!CMON"}

CATALOG: dict[str, Item] = {
    "if-only-you-knew": Item("If Only You Knew (EP)", 1099, "Digital download", "/music", ("if-only-you-knew",)),
    "excuse-my-absence": Item("Excuse My Absence (Album)", 1099, "Digital download", "/music", ("excuse-my-absence",)),
    **{
        f"{beat}/{lease}": Item(f"{title}: {lname}", cents, f"Non-exclusive beat license: {lname}", "/beats",
                                tuple(f"{beat}/{f}" for f in folders), lease)
        for beat, title in BEATS.items()
        for lease, (lname, cents, folders) in LEASES.items()
    },
}
SUPPORT_MIN, SUPPORT_MAX = 1, 1000  # dollars


def stripe_key() -> str:
    return os.environ.get("STRIPE_SECRET_KEY", "").strip()


def media_bucket() -> str:
    return os.environ.get("MEDIA_BUCKET", "").strip()


# ---------------------------------------------------------------- Stripe

class StripeError(Exception):
    pass


def _flatten(data: dict, prefix: str = "") -> list[tuple[str, str]]:
    """Stripe's form encoding: nested dicts and lists become a[b][0][c]=v."""
    out: list[tuple[str, str]] = []
    for k, v in data.items():
        key = f"{prefix}[{k}]" if prefix else str(k)
        if isinstance(v, dict):
            out += _flatten(v, key)
        elif isinstance(v, list):
            for i, x in enumerate(v):
                out += _flatten(x, f"{key}[{i}]") if isinstance(x, dict) else [(f"{key}[{i}]", str(x))]
        elif isinstance(v, bool):
            out.append((key, "true" if v else "false"))
        elif v is not None:
            out.append((key, str(v)))
    return out


def stripe(method: str, path: str, data: dict | None = None) -> dict:
    body = urllib.parse.urlencode(_flatten(data)).encode() if data else None
    req = urllib.request.Request(f"https://api.stripe.com/v1/{path}", data=body, method=method)
    req.add_header("Authorization", f"Bearer {stripe_key()}")
    if body:
        req.add_header("Content-Type", "application/x-www-form-urlencoded")
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            return json.load(r)
    except urllib.error.HTTPError as e:
        try:
            msg = json.load(e).get("error", {}).get("message", "")
        except Exception:
            msg = ""
        # Stripe's messages can quote part of a key; never pass that on.
        msg = re.sub(r"\b(sk|rk|pk)_(test|live)_\S*", "[key]", msg)
        _last_error["message"] = f"{e.code}: {msg}"[:200] if msg else f"HTTP {e.code}"
        print(f"stripe {method} {path}: {_last_error['message']}", flush=True)
        raise StripeError(msg or f"Stripe answered {e.code}") from None
    except urllib.error.URLError as e:
        _last_error["message"] = f"network: {e.reason}"[:200]
        raise StripeError(f"Couldn't reach Stripe ({e.reason})") from None


def paid_session(session_id: str) -> dict | None:
    """The Checkout Session if it exists and is paid, else None."""
    if not re.fullmatch(r"cs_(test|live)_[A-Za-z0-9]{10,200}", session_id or ""):
        return None
    try:
        s = stripe("GET", f"checkout/sessions/{urllib.parse.quote(session_id)}")
    except StripeError:
        return None
    return s if s.get("payment_status") in ("paid", "no_payment_required") else None


# ---------------------------------------------------------------- Cloud Storage

_token: dict = {"value": "", "until": 0.0}


def _gcs_token() -> str:
    if _token["value"] and time.time() < _token["until"]:
        return _token["value"]
    req = urllib.request.Request(
        "http://metadata.google.internal/computeMetadata/v1/instance/service-accounts/default/token",
        headers={"Metadata-Flavor": "Google"},
    )
    with urllib.request.urlopen(req, timeout=5) as r:
        t = json.load(r)
    _token.update(value=t["access_token"], until=time.time() + int(t.get("expires_in", 300)) - 60)
    return _token["value"]


def _gcs(url: str, data: bytes | None = None, content_type: str | None = None):
    req = urllib.request.Request(url, data=data, method="POST" if data is not None else "GET")
    req.add_header("Authorization", f"Bearer {_gcs_token()}")
    if content_type:
        req.add_header("Content-Type", content_type)
    return urllib.request.urlopen(req, timeout=30)


def _list_folder(folder: str) -> list[dict]:
    prefix = urllib.parse.quote(f"store/{folder}/", safe="")
    with _gcs(f"https://storage.googleapis.com/storage/v1/b/{media_bucket()}/o?prefix={prefix}&fields=items(name,size)") as r:
        items = json.load(r).get("items", [])
    return [
        {"file": i["name"][len("store/"):], "size": int(i.get("size", 0))}
        for i in items
        if not i["name"].endswith("/") and not i["name"].rsplit("/", 1)[-1].startswith(".")
    ]


def list_files(item_id: str) -> list[dict]:
    """The files an item delivers, as paths under store/ (e.g. "cmon/mp3/CMON.mp3")."""
    item = CATALOG[item_id]
    return [f for folder in item.folders for f in _list_folder(folder)]


def available(item_id: str) -> bool:
    """An item is on sale only once every folder it delivers has a file in it."""
    item = CATALOG[item_id]
    try:
        return all(_list_folder(folder) for folder in item.folders)
    except Exception:
        return False


def save_signup(record: dict) -> None:
    """Write one sign-up to the private bucket, under signups/<list>/ (ZEAL by default)."""
    folder = record.get("list", "zeal")
    if folder not in ("zeal", "cheatcodes"):
        raise ValueError("unknown sign-up list")
    name = f"signups/{folder}/{time.strftime('%Y%m%dT%H%M%S')}-{secrets.token_hex(4)}.json"
    url = f"https://storage.googleapis.com/upload/storage/v1/b/{media_bucket()}/o?uploadType=media&name={urllib.parse.quote(name, safe='')}"
    with _gcs(url, json.dumps(record).encode(), "application/json"):
        pass


# ---------------------------------------------------------------- routes

def _back(path: str, **params: str) -> RedirectResponse:
    q = f"?{urllib.parse.urlencode(params)}" if params else ""
    return RedirectResponse(f"{SITE_URL}{path}{q}", status_code=303)


def key_kind(key: str) -> str | None:
    """Which kind of Stripe key is set (never the key itself), to spot a
    publishable key pasted where the secret one belongs."""
    if not key:
        return None
    m = re.match(r"(sk|rk|pk)_(test|live)_", key)
    return m.group(0)[:-1] if m else "unrecognised"


@router.get("/api/store/status")
def store_status():
    key = stripe_key()
    kind = key_kind(key)
    return {
        "enabled": bool(key and media_bucket()) and kind in ("sk_test", "sk_live", "rk_test", "rk_live"),
        "mode": "live" if kind and kind.endswith("live") else "test" if key else None,
        "key": kind,
        "last_error": _last_error["message"],
    }


_last_error: dict = {"message": None}


_available_cache: dict = {"at": 0.0, "items": []}


@router.get("/api/store/available")
def store_available():
    """Which items can be bought right now; pages use it to label the rest "coming soon"."""
    if time.time() - _available_cache["at"] > 300:
        _available_cache.update(at=time.time(), items=[i for i in CATALOG if media_bucket() and available(i)])
    return JSONResponse({"items": _available_cache["items"]}, headers={"Access-Control-Allow-Origin": "*", "Cache-Control": "public, max-age=120"})


@router.post("/api/store/checkout")
async def checkout(request: Request):
    form = await request.form(max_files=0, max_fields=4)
    item_id = str(form.get("item") or "")
    item = CATALOG.get(item_id)
    if not item:
        return _back("/music", checkout="unknown")
    if not stripe_key():
        return _back(item.back, checkout="unavailable")
    if not available(item_id):
        return _back(item.back, checkout="soon")
    extra = {}
    if item.license:
        extra["custom_text"] = {"submit": {"message": f"This is a non-exclusive {LEASES[item.license][0]}. By paying you agree to its terms at {SITE_URL}/licenses#{item.license}."}}
    try:
        s = stripe("POST", "checkout/sessions", {
            **extra,
            "mode": "payment",
            "line_items": [{"quantity": 1, "price_data": {"currency": "usd", "unit_amount": item.cents,
                                                          "product_data": {"name": item.name, "description": item.kind}}}],
            "metadata": {"item": item_id, **({"license": item.license} if item.license else {})},
            "success_url": f"{APP_URL}/store/thanks?session_id={{CHECKOUT_SESSION_ID}}",
            "cancel_url": f"{SITE_URL}{item.back}?checkout=cancelled",
            "allow_promotion_codes": True,
        })
    except StripeError:
        return _back(item.back, checkout="error")
    return RedirectResponse(s["url"], status_code=303)


@router.post("/api/store/support")
async def support(request: Request):
    form = await request.form(max_files=0, max_fields=4)
    try:
        dollars = int(float(str(form.get("amount") or "0")))
    except ValueError:
        dollars = 0
    monthly = str(form.get("frequency") or "") == "monthly"
    if not SUPPORT_MIN <= dollars <= SUPPORT_MAX:
        return _back("/support", checkout="amount")
    if not stripe_key():
        return _back("/support", checkout="unavailable")
    price = {"currency": "usd", "unit_amount": dollars * 100, "product_data": {"name": "Support YeahMel"}}
    if monthly:
        price["recurring"] = {"interval": "month"}
    try:
        s = stripe("POST", "checkout/sessions", {
            "mode": "subscription" if monthly else "payment",
            "line_items": [{"quantity": 1, "price_data": price}],
            "metadata": {"item": "support"},
            "success_url": f"{SITE_URL}/support?checkout=thanks",
            "cancel_url": f"{SITE_URL}/support?checkout=cancelled",
        })
    except StripeError:
        return _back("/support", checkout="error")
    return RedirectResponse(s["url"], status_code=303)


@router.get("/api/store/download")
def download(session_id: str = "", file: str = ""):
    s = paid_session(session_id)
    item_id = (s or {}).get("metadata", {}).get("item", "")
    if item_id not in CATALOG:
        return JSONResponse({"error": "This download link isn't valid. Open the link from your receipt page."}, status_code=403)
    names = {f["file"] for f in list_files(item_id)}
    if file not in names:
        return JSONResponse({"error": "No such file in this order."}, status_code=404)
    obj = urllib.parse.quote(f"store/{file}", safe="")
    r = _gcs(f"https://storage.googleapis.com/storage/v1/b/{media_bucket()}/o/{obj}?alt=media")

    def chunks():
        with r:
            while block := r.read(1 << 20):
                yield block

    headers = {"Content-Disposition": f"attachment; filename*=UTF-8''{urllib.parse.quote(file.rsplit('/', 1)[-1])}", "Cache-Control": "private, no-store"}
    if r.headers.get("Content-Length"):
        headers["Content-Length"] = r.headers["Content-Length"]
    return StreamingResponse(chunks(), media_type=r.headers.get("Content-Type", "application/octet-stream"), headers=headers)


THANKS = """<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex"><title>Thank you | YeahMel</title>
<style>
body{{margin:0;min-height:100vh;font:17px/1.6 system-ui,-apple-system,'Segoe UI',sans-serif;color:#fff3f6;
background:radial-gradient(60% 50% at 15% 10%,rgba(252,1,17,.4),transparent 70%),radial-gradient(60% 50% at 90% 90%,rgba(251,4,110,.45),transparent 70%),#050304}}
main{{max-width:640px;margin:0 auto;padding:12vh 22px 60px}}
h1{{font-size:clamp(34px,6vw,52px);line-height:1.05;margin:0 0 12px;letter-spacing:-.02em}}
p{{color:#d8bcc6}} a{{color:#ff2d8f}}
ul{{list-style:none;padding:0;margin:28px 0}} li{{margin:10px 0}}
.dl{{display:flex;justify-content:space-between;gap:12px;align-items:center;padding:14px 18px;border-radius:16px;
border:1px solid rgba(251,4,110,.4);background:rgba(22,12,16,.7);color:#fff;text-decoration:none;font-weight:650}}
.dl:hover{{border-color:#fb046e;box-shadow:0 12px 40px -18px rgba(251,4,110,.9)}}
.dl span{{color:#a88a96;font-weight:400;font-size:14px;white-space:nowrap}}
.note{{font-size:14px;color:#a88a96}}
</style></head><body><main>{body}</main></body></html>"""


def _size(n: int) -> str:
    return f"{n / 1e6:.1f} MB" if n >= 1e6 else f"{max(1, n // 1000)} KB"


@router.get("/store/thanks", response_class=HTMLResponse)
def thanks(session_id: str = ""):
    s = paid_session(session_id)
    item_id = (s or {}).get("metadata", {}).get("item", "")
    item = CATALOG.get(item_id)
    if not item:
        body = (f"<h1>We couldn't find that order.</h1><p>If you paid, check your email receipt from Stripe and write to "
                f"<a href='mailto:hello@yeahmel.com'>hello@yeahmel.com</a> with it. We'll send your files.</p>"
                f"<p><a href='{SITE_URL}'>Back to yeahmel.com</a></p>")
        return HTMLResponse(THANKS.format(body=body), status_code=404)
    try:
        files = list_files(item_id)
    except Exception:
        files = []
    sid = urllib.parse.quote(session_id)
    links = "".join(
        f"<li><a class='dl' href='{APP_URL}/api/store/download?session_id={sid}&amp;file={urllib.parse.quote(f['file'])}'>"
        f"{html.escape(f['file'].rsplit('/', 1)[-1])}<span>{_size(f['size'])} ↓</span></a></li>"
        for f in files
    ) or "<li><p>Your files are being prepared. We'll email them to you shortly.</p></li>"
    body = (f"<h1>Thank you.</h1><p>Your support keeps independent music independent. Here’s <strong>{html.escape(item.name)}</strong>.</p>"
            f"<ul>{links}</ul>"
            + (f"<p>Your license: <a href='{SITE_URL}/licenses#{item.license}'>{html.escape(LEASES[item.license][0])} terms</a>. "
               f"Credit the beat as <strong>Prod. by YeahMel</strong>.</p>" if item.license else "")
            + f"<p class='note'>Bookmark this page: these links keep working for your order. "
            f"Stripe emailed your receipt. Questions: <a href='mailto:hello@yeahmel.com'>hello@yeahmel.com</a>.</p>"
            f"<p><a href='{SITE_URL}'>Back to yeahmel.com</a></p>")
    return HTMLResponse(THANKS.format(body=body))


EMAIL = re.compile(r"^[^@\s]{1,64}@[^@\s]{1,255}\.[^@\s]{2,}$")


@router.post("/api/zeal/join")
async def zeal_join(request: Request):
    form = await request.form(max_files=0, max_fields=6)
    if str(form.get("website") or ""):  # hidden field only bots fill in
        return _back("/zeal", joined="1")
    email = str(form.get("email") or "").strip()[:254]
    if not EMAIL.match(email):
        return _back("/zeal", joined="email")
    if not media_bucket():
        return _back("/zeal", joined="unavailable")
    record = {
        "name": str(form.get("name") or "").strip()[:100],
        "email": email,
        "heard": str(form.get("heard") or "").strip()[:200],
        "updates": str(form.get("updates") or "") == "yes",
        "at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }
    try:
        save_signup(record)
    except Exception:
        return _back("/zeal", joined="error")
    return _back("/zeal", joined="1")


@router.post("/api/cheatcodes/join")
async def cheatcodes_join(request: Request):
    """The CHEATCODES launch list: one email, saved like a ZEAL sign-up."""
    form = await request.form(max_files=0, max_fields=4)

    def back(result: str) -> RedirectResponse:
        return RedirectResponse(f"{CHEATCODES_URL}?joined={result}#waitlist", status_code=303)

    if str(form.get("website") or ""):  # hidden field only bots fill in
        return back("1")
    email = str(form.get("email") or "").strip()[:254]
    if not EMAIL.match(email):
        return back("email")
    if not media_bucket():
        return back("unavailable")
    record = {
        "list": "cheatcodes",
        "email": email,
        "at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }
    try:
        save_signup(record)
    except Exception:
        return back("error")
    return back("1")
