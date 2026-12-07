import type { AppUpdateHighlight } from "@/types/core";

export function UpdateHighlights({ highlights }: { highlights?: AppUpdateHighlight[] }) {
  if (!highlights?.length) return null;
  return (
    <ul className="my-2 max-h-48 w-full space-y-2 overflow-y-auto rounded-lg bg-[var(--recessed-tray)] p-3 text-left text-xs">
      {highlights.map(({ title, detail }, index) => (
        <li key={`${index}:${title}`}>
          <strong>{title}</strong>
          {detail && <p className="line-clamp-2 text-[var(--label-color)]">{detail}</p>}
        </li>
      ))}
    </ul>
  );
}
