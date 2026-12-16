"""Tests for the store (api/store.py) with Stripe and Cloud Storage faked out."""
import pytest
from fastapi.testclient import TestClient

from api import main, store

SESSION = "cs_test_" + "a" * 30


@pytest.fixture
def client(monkeypatch):
    monkeypatch.setenv("STRIPE_SECRET_KEY", "sk_test_dummy")
    monkeypatch.setenv("MEDIA_BUCKET", "bucket")
    calls = []

    def fake_stripe(method, path, data=None):
        calls.append((method, path, data))
        if method == "POST":
            return {"id": SESSION, "url": "https://checkout.stripe.com/c/pay/x"}
        return {"id": SESSION, "payment_status": "paid", "metadata": {"item": "cmon/mp3"}}

    monkeypatch.setattr(store, "stripe", fake_stripe)
    monkeypatch.setattr(store, "list_files", lambda item: [{"file": "cmon/mp3/CMON.mp3", "size": 4_200_000}])
    monkeypatch.setattr(store, "available", lambda item: True)
    c = TestClient(main.app, follow_redirects=False)
    c.calls = calls
    return c


def test_checkout_uses_the_catalog_price_not_the_form(client):
    r = client.post("/api/store/checkout", data={"item": "cmon/mp3", "price": "1"})
    assert r.status_code == 303 and r.headers["location"].startswith("https://checkout.stripe.com/")
    _, path, data = client.calls[-1]
    assert path == "checkout/sessions"
    assert data["line_items"][0]["price_data"]["unit_amount"] == 3000
    assert data["metadata"] == {"item": "cmon/mp3", "license": "mp3"}
    assert "/licenses#mp3" in data["custom_text"]["submit"]["message"]
    assert data["success_url"].endswith("/store/thanks?session_id={CHECKOUT_SESSION_ID}")


def test_unknown_item_goes_back_without_calling_stripe(client):
    r = client.post("/api/store/checkout", data={"item": "free-stuff"})
    assert r.status_code == 303 and "checkout=unknown" in r.headers["location"]
    assert client.calls == []


def test_without_a_key_checkout_says_unavailable(client, monkeypatch):
    monkeypatch.delenv("STRIPE_SECRET_KEY")
    r = client.post("/api/store/checkout", data={"item": "cmon/mp3"})
    assert "checkout=unavailable" in r.headers["location"]


def test_monthly_support_is_a_subscription(client):
    r = client.post("/api/store/support", data={"amount": "10", "frequency": "monthly"})
    assert r.status_code == 303
    _, _, data = client.calls[-1]
    assert data["mode"] == "subscription"
    assert data["line_items"][0]["price_data"]["recurring"] == {"interval": "month"}
    assert client.post("/api/store/support", data={"amount": "0"}).headers["location"].endswith("checkout=amount")


def test_thanks_page_lists_the_paid_files(client):
    r = client.get("/store/thanks", params={"session_id": SESSION})
    assert r.status_code == 200
    assert "CMON.mp3" in r.text and "4.2 MB" in r.text


def test_thanks_and_download_refuse_unpaid_or_bad_sessions(client, monkeypatch):
    assert client.get("/store/thanks", params={"session_id": "nope"}).status_code == 404
    monkeypatch.setattr(store, "stripe", lambda *a, **k: {"payment_status": "unpaid", "metadata": {"item": "cmon/mp3"}})
    assert client.get("/api/store/download", params={"session_id": SESSION, "file": "cmon/mp3/CMON.mp3"}).status_code == 403


def test_download_refuses_files_outside_the_order(client):
    r = client.get("/api/store/download", params={"session_id": SESSION, "file": "../../signups/zeal/x.json"})
    assert r.status_code == 404


def test_zeal_join_saves_and_rejects_bad_email(client, monkeypatch):
    saved = []
    monkeypatch.setattr(store, "save_signup", saved.append)
    r = client.post("/api/zeal/join", data={"name": "Niece", "email": "fan@example.com", "updates": "yes"})
    assert r.headers["location"].endswith("/zeal?joined=1") and saved[0]["email"] == "fan@example.com"
    assert client.post("/api/zeal/join", data={"email": "nope"}).headers["location"].endswith("joined=email")
    client.post("/api/zeal/join", data={"email": "bot@example.com", "website": "spam"})
    assert len(saved) == 1


def test_cheatcodes_join_saves_to_its_own_list(client, monkeypatch):
    saved = []
    monkeypatch.setattr(store, "save_signup", saved.append)
    monkeypatch.setattr(store, "media_bucket", lambda: "bucket")
    r = client.post("/api/cheatcodes/join", data={"email": "producer@example.com"})
    assert r.status_code == 303 and r.headers["location"].endswith("cheatcodes.html?joined=1#waitlist")
    assert saved[0] == {"list": "cheatcodes", "email": "producer@example.com", "at": saved[0]["at"]}
    assert "joined=email" in client.post("/api/cheatcodes/join", data={"email": "nope"}).headers["location"]
    client.post("/api/cheatcodes/join", data={"email": "bot@example.com", "website": "spam"})
    assert len(saved) == 1


def test_signup_lists_are_fixed():
    with pytest.raises(ValueError):
        store.save_signup({"list": "../secrets", "email": "x@example.com"})


def test_stripe_form_encoding():
    flat = dict(store._flatten({"line_items": [{"quantity": 1, "price_data": {"unit_amount": 3000}}], "x": True}))
    assert flat == {"line_items[0][quantity]": "1", "line_items[0][price_data][unit_amount]": "3000", "x": "true"}


def test_status_names_the_key_kind_but_never_the_key(client, monkeypatch):
    monkeypatch.setenv("STRIPE_SECRET_KEY", "pk_test_secretvalue123")
    body = client.get("/api/store/status").json()
    assert body["key"] == "pk_test" and body["enabled"] is False
    assert "secretvalue" not in str(body)


def test_stripe_errors_are_reported_without_key_fragments(monkeypatch):
    import io, urllib.error
    monkeypatch.setenv("STRIPE_SECRET_KEY", "sk_test_x")
    err = urllib.error.HTTPError("u", 401, "no", {}, io.BytesIO(b'{"error":{"message":"Invalid API Key provided: sk_test_****abcd"}}'))
    monkeypatch.setattr(store.urllib.request, "urlopen", lambda *a, **k: (_ for _ in ()).throw(err))
    with pytest.raises(store.StripeError):
        store.stripe("GET", "balance")
    assert store._last_error["message"] == "401: Invalid API Key provided: [key]"


def test_lease_tiers_price_and_deliver_as_listed():
    assert store.CATALOG["cmon/mp3"].cents == 3000 and store.CATALOG["cmon/mp3"].folders == ("cmon/mp3",)
    assert store.CATALOG["outer/wav"].cents == 5000 and set(store.CATALOG["outer/wav"].folders) == {"outer/wav", "outer/mp3"}
    assert store.CATALOG["letsgo/trackout"].cents == 10000 and "letsgo/stems" in store.CATALOG["letsgo/trackout"].folders
    assert store.CATALOG["mrclean/premium"].cents == 25000


def test_items_without_files_are_not_sold(client, monkeypatch):
    monkeypatch.setattr(store, "available", lambda item: False)
    r = client.post("/api/store/checkout", data={"item": "cmon/wav"})
    assert r.headers["location"].endswith("/beats?checkout=soon")
    assert client.calls == []


def test_thanks_page_links_the_license(client):
    r = client.get("/store/thanks", params={"session_id": SESSION})
    assert "/licenses#mp3" in r.text and "Prod. by YeahMel" in r.text
