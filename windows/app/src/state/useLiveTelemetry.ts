import { useCallback, useRef, useState } from "react";
import type { ProxyGateStatus, TelemetryJson } from "@/types/core";
import { INITIAL_TELEMETRY } from "./nodeHelpers";
import { sameJson, stabilizeTelemetry } from "./shieldSync";

// Polls and pushes share one daemon sequence. A poll already in flight when a live
// update arrives cannot replace it, including across a restart or a legacy daemon.
export function useLiveTelemetry() {
  const [snapshot, setSnapshotState] = useState<TelemetryJson>(INITIAL_TELEMETRY);
  const [gateStatus, setGate] = useState<ProxyGateStatus | null>(null);
  const latest = useRef<ProxyGateStatus | null>(null);
  const gateEpoch = useRef(0);

  const setGateStatus = useCallback((next: ProxyGateStatus, startedAt?: number) => {
    const previous = latest.current;
    if (startedAt !== undefined && gateEpoch.current !== startedAt) return;
    if (previous && previous.daemon_pid === next.daemon_pid &&
        (next.status_revision ?? -1) < (previous.status_revision ?? -1)) return;
    if (previous?.running !== next.running || previous.mode !== next.mode ||
        previous.daemon_pid !== next.daemon_pid || previous.status_revision !== next.status_revision) {
      gateEpoch.current++;
    }
    latest.current = next;
    setGate((prev) => sameJson(prev, next) ? prev : next);
    setSnapshotState((prev) => prev.defenses.gate_running === next.running && prev.defenses.gate_mode === next.mode
      ? prev
      : { ...prev, defenses: { ...prev.defenses, gate_running: next.running, gate_mode: next.mode } });
  }, []);

  const setSnapshot = useCallback((next: TelemetryJson) => {
    const gate = latest.current ?? { running: false, mode: "stopped" };
    setSnapshotState((prev) => stabilizeTelemetry(prev, next, gate));
  }, []);

  return { snapshot, setSnapshot, setSnapshotState, gateStatus, setGateStatus, gateEpoch };
}
