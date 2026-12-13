const key = "guardian.firstUnlock.v6";
type History = Record<string, number>;

function history(): History | null {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return null;
    const data: unknown = JSON.parse(raw);
    if (!data || typeof data !== "object" || Array.isArray(data)) return null;
    return data as History;
  } catch {
    return null;
  }
}

export function recordUnlocks(level: number, now = Date.now()): void {
  if (!Number.isInteger(level) || level < 1 || level > 9) return;
  const old = history();
  const dates = { ...old };
  for (let i = 1; i <= level; i++) dates[i] ??= old ? now : 0;
  if (old && Object.keys(old).length === Object.keys(dates).length) return;
  try {
    localStorage.setItem(key, JSON.stringify(dates));
  } catch {
    // No persistent storage. The reverse will show the unknown-date label.
  }
}

export function acquisitionLabel(level: number, unlocked: boolean, minPower: number): string {
  const date = history()?.[level];
  if (date && Number.isFinite(date) && date > 0 && date <= 8.64e15) {
    return "首次记录解锁 · " + new Date(date).toLocaleString("zh-CN", { dateStyle: "medium", timeStyle: "short" });
  }
  if (level === 1) return "初始卡面";
  return date === 0 || unlocked ? "获得时间未记录" : `${minPower} 分解锁`;
}
