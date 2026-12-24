import { describe, expect, test } from "bun:test";
import type { Device } from "../lib/api";
import { visibleDevices } from "./useDevices";

const device = (name: string) => ({ name }) as Device;

describe("visibleDevices", () => {
  test("shows the inventory while there is no scan", () => {
    const devices = [device("a")];
    expect(visibleDevices(null, { kind: "done", devices })).toBe(devices);
  });

  test("a scan wins even when the inventory finishes after it", () => {
    const scanned = [device("scan")];
    expect(visibleDevices(scanned, { kind: "done", devices: [device("inventory")] })).toBe(scanned);
    expect(visibleDevices(scanned, { kind: "loading" })).toBe(scanned);
  });

  test("an empty scan is still a scan", () => {
    expect(visibleDevices([], { kind: "done", devices: [device("a")] })).toEqual([]);
  });

  test("has nothing to show before a read ends or after it fails", () => {
    expect(visibleDevices(null, { kind: "idle" })).toBeNull();
    expect(visibleDevices(null, { kind: "loading" })).toBeNull();
    expect(visibleDevices(null, { kind: "error", message: "x" })).toBeNull();
  });
});
