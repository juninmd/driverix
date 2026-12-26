import { useEffect } from "react";
import { type DevicesState, visibleDevices } from "../hooks/useDevices";
import type { Device } from "../lib/api";
import { Devices } from "./Devices";

interface Props {
  /** Devices of the last scan, or null when none finished yet. */
  scanned: Device[] | null;
  inventory: DevicesState;
  onLoad: () => void;
}

export function DevicesTab({ scanned, inventory, onLoad }: Props) {
  const needed = scanned === null && inventory.kind === "idle";
  useEffect(() => {
    if (needed) onLoad();
  }, [needed, onLoad]);

  const devices = visibleDevices(scanned, inventory);
  if (devices) return <Devices devices={devices} />;
  if (inventory.kind === "error") {
    return (
      <div className="error" role="alert">
        Não foi possível ler os dispositivos: {inventory.message}{" "}
        <button type="button" onClick={onLoad}>
          Tentar de novo
        </button>
      </div>
    );
  }
  return (
    <p className="progress" role="status">
      Lendo os dispositivos…
    </p>
  );
}
