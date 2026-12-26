import type { UpdateOutcome } from "./api";

export interface OutcomeSummary {
  /** Updates Windows Update reported as succeeded (code 2). */
  installed: number;
  /** Outcome rows that did not succeed (failed, aborted, not started, or EULA not accepted). */
  failed: UpdateOutcome[];
  /** Selected updates the install call left without an outcome row (no longer returned by search). */
  missing: number;
}

const NOTES: Record<string, string> = {
  eula: "EULA não aceita; instale manualmente pelo Windows Update",
  download: "o download falhou e nada foi instalado; confira a rede e o espaço em disco",
};

/** Backend notes are short machine codes; show pt-BR copy and pass unknown text through. */
export function outcomeNote(note: string): string {
  return NOTES[note] ?? note;
}

/**
 * Counts every selected update exactly once. A failed Windows Update call returns no outcomes,
 * but those updates were not "not found", so they must not be counted as missing or installed.
 */
export function summarizeOutcomes(
  selected: number,
  outcomes: UpdateOutcome[],
  installError: string | null,
): OutcomeSummary {
  return {
    installed: outcomes.filter((o) => o.resultCode === 2).length,
    failed: outcomes.filter((o) => o.resultCode !== 2),
    missing: installError ? 0 : Math.max(0, selected - outcomes.length),
  };
}
