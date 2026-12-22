/// <reference types="vite/client" />

import '@inertiajs/core'

declare module '@inertiajs/core' {
  export interface InertiaConfig {
    // What `session.flash(key, message)` sends, read with `usePage().flash`.
    flashDataType: { notice?: string; alert?: string }
  }
}
