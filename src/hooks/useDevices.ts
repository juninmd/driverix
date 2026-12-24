import { useCallback, useRef, useState } from "react";
import { api, type Device } from "../lib/api";

export type DevicesState =
  { kind: "idle" } | { kind: "loading" } | { kind: "done"; devices: Device[] } | { kind: "error"; message: string };

/** The list to show: a finished scan is always at least as fresh as the standalone inventory. */
export function visibleDevices(scanned: Device[] | null, inventory: DevicesState): Device[] | null {
  return scanned ?? (inventory.kind === "done" ? inventory.devices : null);
}

/** Reads the hardware alone, in seconds, without the Windows Update search that can take minutes. */
export function useDevices() {
  const [state, setState] = useState<DevicesState>({ kind: "idle" });

  // Switching tabs back and forth must not start a second PowerShell run.
  const inFlight = useRef(false);

  const load = useCallback(async () => {
    if (inFlight.current) return;
    inFlight.current = true;
    setState({ kind: "loading" });
    try {
      setState({ kind: "done", devices: await api.loadDevices() });
    } catch (e) {
      setState({ kind: "error", message: String(e) });
    } finally {
      inFlight.current = false;
    }
  }, []);

  return { state, load };
}
