# The page of `pocketop web`

What a browser shows: all machines, one machine live, its history, what runs on it and its alerts.
Vite, React, TanStack Router and Tailwind, built to static files. The logic is that of the phone app,
from `packages/client`.

```sh
pnpm build    # dist, with a .gz beside every file
pnpm lint
pnpm test
```

The agent puts `dist` into its program when it is compiled, so build the page before `cargo build`.

## Work on it

Run the server, then the dev server:

```sh
pocketop web --no-open --link    # prints a link that ends in #login=…
pnpm dev                  # http://localhost:5173
```

Open `http://localhost:5173/` with the `#login=…` part of the link behind it. The dev server passes
`/api` on to `http://127.0.0.1:7678`. For another port, set `POCKETOP_WEB`, such as
`POCKETOP_WEB=http://127.0.0.1:7690 pnpm dev`.

## Where things go

Everything is below `src`.

| Where | What |
|---|---|
| `routes.tsx` | every address. A screen is a file of its own, loaded apart from the first page |
| `shell.tsx`, `frame.tsx` | the top bar and the list at the side; the head and tabs of one machine |
| `history/`, `running/`, `alerts/`, `details/`, `machines/` | the screens of each area, with its stylesheet |
| `parts/` | what the screens share: graphs, lists, tables, forms, dialogs, states |
| `context.ts`, `use.ts` | what a screen gets (`useScreen`), and the hooks that ask a machine |
| `words.ts`, `style.css` | why a machine is not live; colors and shared styles |

`pnpm dev` also serves `/dev/parts`, all shared parts on one page. It is not in the build.

`dist/licenses.txt` names what the page is built from. `finish.ts` writes it and the `.gz` files.
