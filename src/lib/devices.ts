import type { Device } from "./api";
import { isOldDriver } from "./format";

export type DeviceSort = "inventory" | "problems" | "name" | "oldest";

export const DEVICE_SORTS: Record<DeviceSort, string> = {
  inventory: "Ordem do sistema",
  problems: "Problemas primeiro",
  name: "Nome (A–Z)",
  oldest: "Driver mais antigo",
};

function compareDevices(sort: DeviceSort): ((a: Device, b: Device) => number) | null {
  switch (sort) {
    case "problems":
      return (a, b) => Number(b.problemCode !== 0) - Number(a.problemCode !== 0);
    case "name":
      return (a, b) => (a.name || a.instanceId).localeCompare(b.name || b.instanceId, "pt-BR");
    case "oldest":
      // Unknown dates sort last; ISO strings compare correctly as text.
      return (a, b) => (a.date ?? "9999").localeCompare(b.date ?? "9999");
    default:
      return null;
  }
}

/** Returns a new array; the input keeps the inventory order. Ties keep that order too. */
export function sortDevices(devices: Device[], sort: DeviceSort): Device[] {
  const copy = [...devices];
  const compare = compareDevices(sort);
  return compare ? copy.sort(compare) : copy;
}

export interface IndexedDevice {
  device: Device;
  /** Lowercased text the search box matches against; built once per inventory, not per keystroke. */
  searchText: string;
  old: boolean;
}

export interface DeviceFilter {
  query: string;
  onlyProblems: boolean;
  onlyOld: boolean;
  cls: string;
}

/** Precomputes what filtering needs, so typing only does string `includes` per device. */
export function indexDevices(devices: Device[], now: Date = new Date()): IndexedDevice[] {
  return devices.map((device) => ({
    device,
    searchText:
      `${device.name} ${device.manufacturer} ${device.provider} ${device.vendor} ${device.hint} ${device.instanceId}`.toLowerCase(),
    old: isOldDriver(device.date, device.provider, now),
  }));
}

export function selectDevices(index: IndexedDevice[], filter: DeviceFilter): IndexedDevice[] {
  const q = filter.query.trim().toLowerCase();
  const out: IndexedDevice[] = [];
  for (const entry of index) {
    const { device, searchText, old } = entry;
    if (filter.onlyProblems && device.problemCode === 0) continue;
    if (filter.onlyOld && !old) continue;
    if (filter.cls && device.class !== filter.cls) continue;
    if (q && !searchText.includes(q)) continue;
    out.push(entry);
  }
  return out;
}

/** Sorts indexed entries without recomputing their precomputed `old` flag. */
export function sortIndexedDevices(index: IndexedDevice[], sort: DeviceSort): IndexedDevice[] {
  const copy = [...index];
  const compare = compareDevices(sort);
  return compare ? copy.sort((a, b) => compare(a.device, b.device)) : copy;
}

/** Tab-separated rows with a header, for pasting into a spreadsheet or a bug report. */
export function devicesToTsv(devices: Device[]): string {
  const clean = (s?: string | null) => {
    const flat = (s ?? "").replace(/[\t\r\n]+/g, " ").trim();
    // Spreadsheets run a cell that starts with = + - @ as a formula; a leading quote keeps it text.
    return /^[=+\-@]/.test(flat) ? `'${flat}` : flat;
  };
  const rows = devices.map((d) =>
    [clean(d.name) || clean(d.instanceId), clean(d.class), clean(d.version), clean(d.instanceId)]
      .map((v) => v || "—")
      .join("\t"),
  );
  return ["Dispositivo\tClasse\tVersão\tID", ...rows].join("\n");
}
