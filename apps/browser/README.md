# The page of `pocketop web`

What a browser shows of this computer: all machines, and one machine live. It only shows. Vite, React,
TanStack Router and Tailwind, built to static files. The logic is that of the phone app, from
`packages/client`.

```sh
pnpm build    # dist, with a .gz beside every file
pnpm lint
pnpm test
```

The agent puts `dist` into its program when it is compiled, so build the page before `cargo build`.

## Work on it

Run the server, then the dev server:

```sh
pocketop web --no-open    # prints a link that ends in #login=…
pnpm dev                  # http://localhost:5173
```

Open `http://localhost:5173/` with the `#login=…` part of the link behind it. The dev server passes
`/api` on to `http://127.0.0.1:7678`. For another port, set `POCKETOP_WEB`, such as
`POCKETOP_WEB=http://127.0.0.1:7690 pnpm dev`.

`dist/licenses.txt` names what the page is built from. `finish.ts` writes it and the `.gz` files.
