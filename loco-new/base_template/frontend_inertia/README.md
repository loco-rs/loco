# Frontend

React pages rendered by the app's controllers through [Inertia](https://inertiajs.com).
There is no client-side router and no JSON API: a controller calls
`inertia.render("Home", props)` and `src/pages/Home.tsx` gets the props.

| File | What it is |
|---|---|
| `src/pages/` | One component per page |
| `src/main.tsx` | Starts Inertia and finds the pages |
| `index.html` | The page a browser visit gets; the app puts the page data at `@inertia` |
| `vite.config.ts` | The build, and the development server in front of the app |

## Development

Install the packages once:

```sh
npm install
```

Then run the app and the development server, each in its own terminal, and open
<http://localhost:5173>. A change to a page shows up without a reload.

```sh
cargo loco start
```

```sh
npm run dev
```

## Build

```sh
npm run build
```

`cargo loco start` serves the build in `dist/` at <http://localhost:5150>. A new
build needs no restart.

The guide is at <https://loco.rs/docs/how-to/build-an-inertia-app>.
