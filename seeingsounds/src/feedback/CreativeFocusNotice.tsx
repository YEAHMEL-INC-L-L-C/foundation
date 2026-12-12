// Mel's reminder, shown before any AI suggestions: a yellow box with red text
// and a checkbox to agree to the updated terms and privacy policy. The
// suggestions stay locked until it is ticked; the tick is saved on the device.
import { useId } from 'react';
import { PenLine } from 'lucide-react';

export const FOCUS_REMINDER =
  "Although these features are always available, Mel believes in pushing through any writer's block with pure creative focus.";

export default function CreativeFocusNotice({ agreed, onChange }: { agreed: boolean; onChange: (agreed: boolean) => void }) {
  const id = useId();
  return (
    <div className="focus-notice space-y-3 p-4 sm:p-5" role="note" aria-labelledby={`${id}-title`}>
      <p id={`${id}-title`} className="font-display-wide flex items-center gap-2 text-xs uppercase tracking-wider">
        <PenLine className="h-4 w-4" aria-hidden="true" />
        Before the suggestions
      </p>
      <p className="text-base font-bold leading-snug sm:text-lg">{FOCUS_REMINDER}</p>
      <p className="text-sm leading-relaxed">
        Seeing Sounds never writes your lyrics for you, never changes your voice to sound like someone else, and never makes songs or
        audio. It gives quick ideas: schemes, wordplay, timing, emphasis, conviction and enunciation. You have the final say on what you
        write, record, produce and release.
      </p>
      <label htmlFor={`${id}-agree`} className="flex cursor-pointer items-start gap-3 border-t border-[#fc0111]/30 pt-3 text-sm font-semibold">
        <input
          id={`${id}-agree`}
          type="checkbox"
          checked={agreed}
          onChange={(e) => onChange(e.target.checked)}
          className="mt-0.5 h-5 w-5 shrink-0 cursor-pointer"
        />
        <span>
          I agree to the updated{' '}
          <a href="/terms/#creativity-and-ai" target="_blank" rel="noopener">
            Terms of Service
          </a>{' '}
          and{' '}
          <a href="/privacy/#ai-song-feedback" target="_blank" rel="noopener">
            Privacy Policy
          </a>
          .
        </span>
      </label>
    </div>
  );
}
