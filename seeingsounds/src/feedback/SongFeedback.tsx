// Detailed song feedback from the server's /api/feedback (Gemini, grounded in
// the math engine's measurements). Shown only when the server says it's on.
// Mel's creative-focus reminder sits above it, and the feedback stays locked
// until the person ticks its box to agree to the current terms and policy.
import { useEffect, useState } from 'react';
import { MessageSquareText } from 'lucide-react';
import CreativeFocusNotice from './CreativeFocusNotice.tsx';
import { hasAgreed, setAgreed } from './consent.ts';

interface Timed {
  time: string;
  note: string;
}

/** Quick writing ideas. Never finished lyrics: the artist writes every word. */
export interface Suggestion {
  kind: 'scheme' | 'wordplay' | 'timing' | 'emphasis' | 'conviction' | 'enunciation' | string;
  time: string;
  idea: string;
}

const KIND_LABEL: Record<string, string> = {
  scheme: 'Scheme',
  wordplay: 'Wordplay',
  timing: 'Timing',
  emphasis: 'Emphasis',
  conviction: 'Conviction',
  enunciation: 'Enunciation',
};

export interface Feedback {
  summary: string;
  feeling: { mood: string; atmosphere: string; energy_arc: string };
  lyrics: {
    themes: string[];
    story: string;
    breakdown: { start: string; end: string; section: string; notes: string }[];
    standout_lines: { time: string; line: string; why: string }[];
  };
  delivery: { enunciation: string; flow: string; clarity_notes: Timed[] };
  mainstream: { appeal: string; hook_strength: string; comparable_lanes: string[]; playlist_fit: string[] };
  /** Missing from servers older than the Dec 12, 2026 policy. */
  suggestions?: Suggestion[];
  mix: { area: string; time: string; note: string; fix: string }[];
  next_steps: string[];
  measurement_notes: string;
}

/** "1:23" -> 83 seconds, or null for "throughout" and the like. */
function parseTime(t: string): number | null {
  const m = /^(\d+):(\d{2})$/.exec(t.trim());
  return m ? Number(m[1]) * 60 + Number(m[2]) : null;
}

function Stamp({ t, onSeek }: { t: string; onSeek: (sec: number) => void }) {
  const sec = parseTime(t);
  if (sec === null) return <span className="text-xs text-[#9a86c2]">{t}</span>;
  return (
    <button type="button" onClick={() => onSeek(sec)} className="font-mono text-xs text-[#ff2d95] hover:underline">
      {t}
    </button>
  );
}

function Block({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="space-y-2 rounded-xl border border-[#2e1a5c] p-4">
      <h3 className="font-display-wide text-lg">{title}</h3>
      {children}
    </div>
  );
}

const P = ({ label, text }: { label: string; text: string }) =>
  text ? (
    <p className="text-sm leading-relaxed">
      <span className="text-[#9a86c2]">{label}: </span>
      {text}
    </p>
  ) : null;

export default function SongFeedback({ file, onSeek }: { file: File; onSeek: (sec: number) => void }) {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [lyrics, setLyrics] = useState('');
  const [notes, setNotes] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [agreed, setAgreedState] = useState(() => hasAgreed());

  const agree = (value: boolean) => {
    setAgreed(value);
    setAgreedState(value);
  };

  useEffect(() => {
    let live = true;
    fetch('/api/feedback/status')
      .then((r) => (r.ok ? r.json() : { enabled: false }))
      .then((j: { enabled?: boolean }) => live && setEnabled(!!j.enabled))
      .catch(() => live && setEnabled(false));
    return () => {
      live = false;
    };
  }, []);

  // A new song clears the last song's feedback.
  useEffect(() => {
    setFeedback(null);
    setError(null);
  }, [file]);

  if (!enabled) return null;

  const run = async () => {
    if (!agreed) return;
    setBusy(true);
    setError(null);
    try {
      const form = new FormData();
      form.append('audio', file, file.name);
      form.append('title', file.name.replace(/\.[^.]+$/, ''));
      if (lyrics.trim()) form.append('lyrics', lyrics);
      if (notes.trim()) form.append('notes', notes);
      const res = await fetch('/api/feedback', { method: 'POST', body: form });
      const json = (await res.json().catch(() => ({}))) as { feedback?: Feedback; error?: string };
      if (!res.ok || !json.feedback) throw new Error(json.error || 'Feedback failed. Try again.');
      setFeedback(json.feedback);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Feedback failed. Try again.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="space-y-4">
      <div>
        <h2 className="font-display-wide text-xl">Detailed song feedback</h2>
        <p className="text-xs text-[#9a86c2]">
          An AI listens to the song with the measurements above as facts: feeling, lyrics, delivery, quick writing ideas, mainstream
          appeal and mix.
          Your song is sent to Google&apos;s Gemini API for this and deleted from it afterwards. See the{' '}
          <a href="/privacy/" className="underline">
            privacy policy
          </a>
          .
        </p>
      </div>

      <CreativeFocusNotice agreed={agreed} onChange={agree} />

      {!feedback && (
        <div className="space-y-3">
          <textarea
            value={lyrics}
            onChange={(e) => setLyrics(e.target.value)}
            placeholder="Lyrics (optional, helps it check what it hears)"
            rows={4}
            className="w-full rounded-xl border border-[#2e1a5c] bg-[#0f0724] p-3 text-sm"
          />
          <input
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder="Anything you want it to focus on? (optional)"
            className="w-full rounded-xl border border-[#2e1a5c] bg-[#0f0724] p-3 text-sm"
          />
          <button
            type="button"
            onClick={run}
            disabled={busy || !agreed}
            aria-describedby={agreed ? undefined : 'feedback-needs-agreement'}
            className="inline-flex items-center gap-2 rounded-full bg-[#ff2d95] px-5 py-2 font-medium text-[#0f0724] disabled:cursor-not-allowed disabled:opacity-60"
          >
            <MessageSquareText className="h-4 w-4" />
            {busy ? 'Listening… this takes a minute or two' : 'Get detailed feedback'}
          </button>
          {!agreed && (
            <p id="feedback-needs-agreement" className="text-xs text-[#9a86c2]">
              Tick the box in the yellow note to turn feedback on.
            </p>
          )}
          {error && <p className="text-sm text-[#ff4d6d]">{error}</p>}
        </div>
      )}

      {feedback && agreed && (
        <div className="space-y-4">
          <p className="text-base leading-relaxed">{feedback.summary}</p>
          <div className="grid gap-4 md:grid-cols-2">
            <Block title="Feeling and atmosphere">
              <P label="Mood" text={feedback.feeling.mood} />
              <P label="Atmosphere" text={feedback.feeling.atmosphere} />
              <P label="Energy" text={feedback.feeling.energy_arc} />
            </Block>
            <Block title="Mainstream appeal">
              <P label="Appeal" text={feedback.mainstream.appeal} />
              <P label="Hook" text={feedback.mainstream.hook_strength} />
              <P label="Lanes" text={feedback.mainstream.comparable_lanes.join(' · ')} />
              <P label="Playlists" text={feedback.mainstream.playlist_fit.join(' · ')} />
            </Block>
          </div>

          <Block title="Lyrics">
            <P label="Themes" text={feedback.lyrics.themes.join(' · ')} />
            <P label="Story" text={feedback.lyrics.story} />
            <ul className="space-y-2">
              {feedback.lyrics.breakdown.map((b, i) => (
                <li key={i} className="text-sm">
                  <Stamp t={b.start} onSeek={onSeek} /> <span className="text-[#9a86c2]">– {b.end}</span>{' '}
                  <span className="font-medium">{b.section}</span>: {b.notes}
                </li>
              ))}
            </ul>
            {feedback.lyrics.standout_lines.length > 0 && (
              <ul className="space-y-1 border-t border-[#2e1a5c] pt-2">
                {feedback.lyrics.standout_lines.map((l, i) => (
                  <li key={i} className="text-sm">
                    <Stamp t={l.time} onSeek={onSeek} /> “{l.line}” <span className="text-[#9a86c2]">{l.why}</span>
                  </li>
                ))}
              </ul>
            )}
          </Block>

          <Block title="Delivery and enunciation">
            <P label="Enunciation" text={feedback.delivery.enunciation} />
            <P label="Flow" text={feedback.delivery.flow} />
            <ul className="space-y-1">
              {feedback.delivery.clarity_notes.map((c, i) => (
                <li key={i} className="text-sm">
                  <Stamp t={c.time} onSeek={onSeek} /> {c.note}
                </li>
              ))}
            </ul>
          </Block>

          {feedback.suggestions && feedback.suggestions.length > 0 && (
            <Block title="Quick writing ideas">
              <p className="text-xs text-[#9a86c2]">Ideas, not lyrics. Every word is yours to write.</p>
              <ul className="space-y-2">
                {feedback.suggestions.map((g, i) => (
                  <li key={i} className="text-sm">
                    <span className="font-medium">{KIND_LABEL[g.kind] ?? g.kind}</span> <Stamp t={g.time} onSeek={onSeek} />: {g.idea}
                  </li>
                ))}
              </ul>
            </Block>
          )}

          <Block title="Mix notes">
            <ul className="space-y-2">
              {feedback.mix.map((m, i) => (
                <li key={i} className="text-sm">
                  <span className="font-medium">{m.area}</span> <Stamp t={m.time} onSeek={onSeek} />: {m.note}{' '}
                  <span className="text-[#9a86c2]">Fix: {m.fix}</span>
                </li>
              ))}
            </ul>
          </Block>

          <Block title="Next steps">
            <ol className="list-decimal space-y-1 pl-5 text-sm">
              {feedback.next_steps.map((s, i) => (
                <li key={i}>{s}</li>
              ))}
            </ol>
            {feedback.measurement_notes && <P label="About the measurements" text={feedback.measurement_notes} />}
          </Block>

          <button type="button" onClick={() => setFeedback(null)} className="text-sm text-[#9a86c2] underline">
            Ask again
          </button>
        </div>
      )}
    </section>
  );
}
