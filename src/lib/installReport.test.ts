import { describe, expect, test } from "bun:test";
import type { UpdateOutcome } from "./api";
import { outcomeNote, summarizeOutcomes } from "./installReport";

const outcome = (resultCode: number, extra: Partial<UpdateOutcome> = {}): UpdateOutcome => ({
  updateId: "id",
  resultCode,
  hresult: 0,
  rebootRequired: false,
  note: "",
  ...extra,
});

describe("summarizeOutcomes", () => {
  test("counts each succeeded update as installed", () => {
    const s = summarizeOutcomes(2, [outcome(2), outcome(2)], null);
    expect(s.installed).toBe(2);
    expect(s.failed).toEqual([]);
    expect(s.missing).toBe(0);
  });

  test("a failed Windows Update call installs nothing, even with no outcome rows", () => {
    const s = summarizeOutcomes(3, [], "serviço parado");
    expect(s.installed).toBe(0);
    expect(s.failed).toEqual([]);
    expect(s.missing).toBe(0);
  });

  test("updates the search no longer returns are missing, not installed", () => {
    const s = summarizeOutcomes(3, [outcome(2)], null);
    expect(s.installed).toBe(1);
    expect(s.failed).toEqual([]);
    expect(s.missing).toBe(2);
  });

  test("failed and aborted rows are failures, not installed", () => {
    const s = summarizeOutcomes(3, [outcome(2), outcome(0), outcome(3)], null);
    expect(s.installed).toBe(1);
    expect(s.failed.map((o) => o.resultCode)).toEqual([0, 3]);
    expect(s.missing).toBe(0);
  });

  test("an update waiting for its license terms did not fail", () => {
    const eula = outcome(0, { note: "eula" });
    const s = summarizeOutcomes(3, [outcome(2), eula, outcome(4)], null);
    expect(s.installed).toBe(1);
    expect(s.awaitingEula).toEqual([eula]);
    expect(s.failed.map((o) => o.resultCode)).toEqual([4]);
    expect(s.missing).toBe(0);
  });
});

describe("outcomeNote", () => {
  test("translates the backend EULA code", () => {
    expect(outcomeNote("eula")).toContain("EULA não aceita");
  });

  test("explains a failed download", () => {
    expect(outcomeNote("download")).toContain("download falhou");
  });

  test("passes unknown notes through", () => {
    expect(outcomeNote("reboot pendente")).toBe("reboot pendente");
  });
});
