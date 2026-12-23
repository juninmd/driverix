import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import type { Device } from "../lib/api";
import {
  DEVICE_SORTS,
  type DeviceSort,
  devicesToTsv,
  indexDevices,
  selectDevices,
  sortIndexedDevices,
} from "../lib/devices";
import { formatDate, problemText } from "../lib/format";

export function Devices({ devices }: { devices: Device[] }) {
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const searchRef = useRef<HTMLInputElement>(null);

  // "/" focuses the search, as in most table tools, unless the user is already typing somewhere.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest("input, select, textarea, [contenteditable='true']")) return;
      e.preventDefault();
      searchRef.current?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const [onlyProblems, setOnlyProblems] = useState(false);
  const [onlyOld, setOnlyOld] = useState(false);
  const [cls, setCls] = useState("");
  const [sort, setSort] = useState<DeviceSort>("inventory");
  const [copied, setCopied] = useState<"" | "ok" | "fail">("");
  const copiedTimer = useRef<number | undefined>(undefined);

  // A second click must restart the message, and unmount must not leave a timer behind.
  useEffect(() => () => window.clearTimeout(copiedTimer.current), []);

  const clearFilters = () => {
    setQuery("");
    setOnlyProblems(false);
    setOnlyOld(false);
    setCls("");
  };

  const classes = useMemo(() => [...new Set(devices.map((d) => d.class).filter(Boolean))].sort(), [devices]);
  const index = useMemo(() => indexDevices(devices), [devices]);
  const shown = useMemo(
    () => sortIndexedDevices(selectDevices(index, { query: deferredQuery, onlyProblems, onlyOld, cls }), sort),
    [index, deferredQuery, onlyProblems, onlyOld, cls, sort],
  );

  return (
    <>
      <div className="filters">
        <input
          type="search"
          ref={searchRef}
          placeholder="Buscar dispositivo, fabricante ou ID"
          aria-label="Buscar dispositivo"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <select aria-label="Classe" value={cls} onChange={(e) => setCls(e.target.value)}>
          <option value="">Todas as classes</option>
          {classes.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
        <select aria-label="Ordenar" value={sort} onChange={(e) => setSort(e.target.value as DeviceSort)}>
          {Object.entries(DEVICE_SORTS).map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
        <label>
          <input type="checkbox" checked={onlyProblems} onChange={(e) => setOnlyProblems(e.target.checked)} /> Só com
          problema
        </label>
        <label>
          <input type="checkbox" checked={onlyOld} onChange={(e) => setOnlyOld(e.target.checked)} /> Só drivers com 3+
          anos
        </label>
        <span className="count">
          {shown.length} de {devices.length}
        </span>
        <button
          type="button"
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(devicesToTsv(shown.map((e) => e.device)));
              setCopied("ok");
            } catch {
              setCopied("fail");
            }
            window.clearTimeout(copiedTimer.current);
            copiedTimer.current = window.setTimeout(() => setCopied(""), 2500);
          }}
          disabled={shown.length === 0}
        >
          Copiar lista
        </button>
        {copied && (
          <span role="status" className={copied === "ok" ? "okbox" : "error"}>
            {copied === "ok" ? "Lista copiada (TSV)." : "Não foi possível copiar."}
          </span>
        )}
      </div>
      <table className="data-table">
        <caption className="sr-only">Dispositivos encontrados</caption>
        <thead>
          <tr>
            <th scope="col">Dispositivo</th>
            <th scope="col">Classe</th>
            <th scope="col">Fornecedor</th>
            <th scope="col">Versão</th>
            <th scope="col">Data</th>
            <th scope="col">Estado</th>
          </tr>
        </thead>
        <tbody>
          {shown.map(({ device: d, old }) => (
            <tr key={d.instanceId}>
              <td>
                <div className="title">{d.name || d.instanceId}</div>
                <div className="sub mono">{d.hint || (d.hardwareIds[0] ?? d.instanceId)}</div>
              </td>
              <td>{d.class || "—"}</td>
              <td>{d.provider || d.manufacturer || d.vendor || "—"}</td>
              <td className="mono">{d.version || "—"}</td>
              <td>
                {formatDate(d.date)}
                {old && (
                  <span className="chip warn" title="Driver de terceiros com 3 anos ou mais">
                    antigo (3+ anos)
                  </span>
                )}
              </td>
              <td className={d.problemCode === 0 ? "ok" : "bad"}>
                {problemText(d.problemCode)}
                {d.version && !d.signed && (
                  <span className="chip warn" title="O Windows não reporta assinatura digital para o driver instalado">
                    sem assinatura
                  </span>
                )}
              </td>
            </tr>
          ))}
          {shown.length === 0 && (
            <tr>
              <td colSpan={6} className="empty" role="status">
                {devices.length === 0 ? (
                  "Nenhum dispositivo listado."
                ) : (
                  <>
                    Nenhum dispositivo corresponde aos filtros.{" "}
                    <button type="button" onClick={clearFilters}>
                      Limpar filtros
                    </button>
                  </>
                )}
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </>
  );
}
