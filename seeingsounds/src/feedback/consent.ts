// Whether this person has agreed to the current Terms of Service and Privacy
// Policy before using the AI suggestions. There are no accounts, so the answer
// is kept on their device, like the Design panel settings. Changing
// POLICY_VERSION (when the terms or policy change) asks everyone again.

export const POLICY_VERSION = '2026-12-14';

const STORAGE_KEY = 'seeing-sounds.ai-terms.v1';

export interface Consent {
  version: string;
  /** ISO time the box was ticked. */
  acceptedAt: string;
}

function read(storage: Pick<Storage, 'getItem'>): Consent | null {
  try {
    const raw = storage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const saved = JSON.parse(raw) as Partial<Consent>;
    return typeof saved.version === 'string' && typeof saved.acceptedAt === 'string'
      ? { version: saved.version, acceptedAt: saved.acceptedAt }
      : null;
  } catch {
    return null;
  }
}

/** True only if the saved agreement is for the current terms and policy. */
export function hasAgreed(storage: Pick<Storage, 'getItem'> = localStorage): boolean {
  return read(storage)?.version === POLICY_VERSION;
}

/** Saves (or, when unticked, removes) the agreement on this device. */
export function setAgreed(agreed: boolean, storage: Pick<Storage, 'setItem' | 'removeItem'> = localStorage, now = new Date()) {
  try {
    if (agreed) {
      const consent: Consent = { version: POLICY_VERSION, acceptedAt: now.toISOString() };
      storage.setItem(STORAGE_KEY, JSON.stringify(consent));
    } else {
      storage.removeItem(STORAGE_KEY);
    }
  } catch {
    // Private windows can block storage; the tick still counts for this visit.
  }
}
