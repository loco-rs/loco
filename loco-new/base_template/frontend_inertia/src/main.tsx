import { createInertiaApp } from '@inertiajs/react'
import type { ComponentType } from 'react'

// `inertia.render("Home", ..)` shows `pages/Home.tsx`. Each page is its own
// file in the build, loaded on the first visit to it.
const pages = import.meta.glob<{ default: ComponentType }>('./pages/**/*.tsx')

createInertiaApp({
  resolve: async (name) => {
    const page = pages[`./pages/${name}.tsx`]
    if (!page) throw new Error(`There is no page src/pages/${name}.tsx`)
    return (await page()).default
  },
  title: (title) => (title ? `${title} - Loco App` : 'Loco App'),
})
