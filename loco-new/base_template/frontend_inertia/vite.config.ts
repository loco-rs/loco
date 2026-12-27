import { readFile } from 'node:fs/promises'
import { defineConfig, loadEnv, type Plugin, type ViteDevServer } from 'vite'
import react from '@vitejs/plugin-react'

// `npm run dev` serves the sources with hot reload, and the Loco app answers
// everything else. The page a browser visit gets from the app loads the last
// build, so its data is put in `index.html`, which loads the sources.
const SOURCES = /^\/(@|src\/|node_modules\/)/
const PAGE = /<script data-page="app"[^]*?<\/script><div id="app"><\/div>/

function loco(app: string): Plugin {
  let vite: ViteDevServer
  return {
    name: 'loco',
    apply: 'serve',
    configureServer(server) {
      vite = server
    },
    config: () => ({
      server: {
        proxy: {
          '/': {
            target: app,
            selfHandleResponse: true,
            bypass: (req) => (SOURCES.test(req.url ?? '') ? req.url : undefined),
            configure(proxy) {
              proxy.on('proxyReq', (req) => req.removeHeader('accept-encoding'))
              proxy.on('proxyRes', async (from, req, to) => {
                if (!from.headers['content-type']?.startsWith('text/html')) {
                  to.writeHead(from.statusCode ?? 502, from.headers)
                  from.pipe(to)
                  return
                }
                let html = Buffer.concat(await from.toArray()).toString()
                const page = html.match(PAGE)?.[0]
                if (page) {
                  const index = await readFile('index.html', 'utf8')
                  html = await vite.transformIndexHtml(
                    req.url ?? '/',
                    index.replace('@inertia', () => page),
                  )
                }
                const { 'content-length': _, ...headers } = from.headers
                to.writeHead(from.statusCode ?? 502, headers)
                to.end(html)
              })
            },
          },
        },
      },
    }),
  }
}

// The app reads its port from `PORT` too (`config/development.yaml`).
// `loadEnv` takes it from the shell or the app's `.env`.
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, '..', '')
  return {
    plugins: [react(), loco(`http://localhost:${env.PORT || '5150'}`)],
    server: { port: 5173 },
  }
})
