/// <reference types="vite/client" />
const scenes = import.meta.glob<string>("../../../../../assets/guardian/scene-*.jpg", {
  eager: true, import: "default", query: "?url",
});

export function GuardianCardArtwork({ level }: { level: number }) {
  return (
    <img
      alt=""
      draggable={false}
      src={scenes[`../../../../../assets/guardian/scene-${level}.jpg`]}
      className="pointer-events-none absolute inset-0 h-full w-full object-cover"
    />
  );
}
