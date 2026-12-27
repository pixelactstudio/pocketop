// The list is made of the folders in `apps/faces`, so a new one is on the website by itself.
const MANIFESTS = import.meta.glob<string>("../../../faces/*/face.toml", {
  eager: true,
  query: "?raw",
  import: "default",
});
const PICTURES = import.meta.glob<string>("../../../../docs/images/faces/*.png", {
  eager: true,
  query: "?url",
  import: "default",
});

const picture = (name: string) => PICTURES[`../../../../docs/images/faces/${name}.png`]!;

export const FACES = Object.entries(MANIFESTS).map(([path, manifest]) => {
  const name = path.split("/").at(-2)!;
  return {
    name,
    text: /^description = "(.+)"$/m.exec(manifest)![1]!,
    live: { src: picture(name), alt: `The face ${name} with the live numbers of an invented computer` },
    history: {
      src: picture(`${name}-history`),
      alt: `The face ${name} with a day of history of an invented computer`,
    },
  };
});
