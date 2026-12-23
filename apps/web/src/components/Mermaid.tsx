import { useEffect, useId, useState } from "react";

/** A diagram from a `mermaid` code block, drawn in the browser with the colors of the page. */
export function Mermaid({ chart }: { chart: string }) {
  const id = `diagram-${useId().replace(/\W/g, "")}`;
  const [svg, setSvg] = useState<string>();
  const [dark, setDark] = useState<boolean>();

  useEffect(() => {
    const root = document.documentElement;
    const look = () => setDark(root.classList.contains("dark"));
    look();
    const observer = new MutationObserver(look);
    observer.observe(root, { attributeFilter: ["class"] });
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (dark === undefined) return;
    let current = true;
    void (async () => {
      const [{ default: mermaid }] = await Promise.all([
        import("mermaid"),
        // It measures the texts, so the font has to be there first.
        document.fonts.load("16px 'Geist Variable'"),
      ]);
      const [ground, box, line, text, group] = dark
        ? ["#121212", "#1e2833", "#6aabf1", "#e6e6e6", "#181818"]
        : ["#ffffff", "#e8f1fb", "#1f6fc0", "#1c1c1c", "#f6f6f6"];
      mermaid.initialize({
        startOnLoad: false,
        theme: "base",
        fontFamily: "'Geist Variable', sans-serif",
        flowchart: { curve: "basis" },
        themeVariables: {
          darkMode: dark,
          fontSize: "15px",
          background: ground,
          primaryColor: box,
          primaryBorderColor: line,
          primaryTextColor: text,
          lineColor: line,
          textColor: text,
          clusterBkg: group,
          clusterBorder: dark ? "#3a3a3a" : "#d4d4d4",
          edgeLabelBackground: ground,
          noteBkgColor: group,
          noteTextColor: text,
          noteBorderColor: line,
          actorBkg: box,
          activationBkgColor: group,
        },
      });
      const drawn = await mermaid.render(id, chart.replaceAll("\\n", "\n"));
      if (current) setSvg(drawn.svg);
    })().catch(console.error);
    return () => {
      current = false;
    };
  }, [chart, dark, id]);

  // Until it is drawn, and without JavaScript, the source says the same.
  if (!svg) return <pre className="overflow-x-auto text-xs text-fd-muted-foreground">{chart}</pre>;
  return (
    <div
      className="my-6 overflow-x-auto [&>svg]:mx-auto"
      // The text is our own, and mermaid cleans what it draws.
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}
