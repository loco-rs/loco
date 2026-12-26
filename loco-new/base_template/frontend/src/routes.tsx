import { createBrowserRouter } from 'react-router'
import { App } from './App'
import { ForgotPassword } from './auth/ForgotPassword'
import { Login } from './auth/Login'
import { RequireAuth } from './auth/RequireAuth'
import { ResetPassword } from './auth/ResetPassword'
import { Home } from './pages/Home'
// scaffold:imports

export const router = createBrowserRouter([
  {
    path: '/',
    element: <App />,
    children: [
      { index: true, element: <Home /> },
      { path: 'login', element: <Login /> },
      { path: 'passwords/new', element: <ForgotPassword /> },
      { path: 'passwords/:token/edit', element: <ResetPassword /> },
      {
        element: <RequireAuth />,
        children: [
          // scaffold:routes
        ],
      },
    ],
  },
])
