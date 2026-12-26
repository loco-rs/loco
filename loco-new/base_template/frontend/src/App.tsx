import { Link, Outlet, useNavigate } from 'react-router'
import { del } from './api/client'
import { clearToken, getToken } from './auth/token'

export function App() {
  const navigate = useNavigate()
  const isAuthenticated = getToken() !== null

  async function handleLogout() {
    try {
      await del('/api/session')
    } catch {
      // Sign out here even if the server could not be reached.
    } finally {
      clearToken()
      navigate('/login')
    }
  }

  return (
    <div>
      <nav>
        <Link to="/">Home</Link>
        {isAuthenticated && (
          <button type="button" onClick={handleLogout}>
            Logout
          </button>
        )}
      </nav>
      <Outlet />
    </div>
  )
}
