/// <reference types="vite/client" />
const scenes = import.meta.glob<string>("../../../../../assets/guardian/scene-*.jpg", {
  eager: true, import: "default", query: "?url",
});

export function GuardianCardArtwork({
  level,
  loading = "eager",
}: {
  level: number;
  loading?: "eager" | "lazy";
}) {
  return (
    <img
      alt=""
      draggable={false}
      width={1024}
      height={640}
      loading={loading}
      decoding="async"
      src={scenes[`../../../../../assets/guardian/scene-${level}.jpg`]}
      className="pointer-events-none absolute inset-0 h-full w-full object-cover"
    />
  );
}
