import { loader } from "fumadocs-core/source";
import { defineDocs } from "fumadocs-mdx/macro";

export const docs = defineDocs({ dir: "../../docs" });

export const source = loader({ source: docs.toFumadocsSource(), baseUrl: "/docs" });
