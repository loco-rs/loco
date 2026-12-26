import { Link } from 'react-router'

export function Home() {
  return (
    <div>
      <h1>Welcome to Loco</h1>
      <nav>
        <ul>
          {/* scaffold:nav */}
        </ul>
      </nav>
      <p>
        <Link to="/login">Log in</Link> to get started.
      </p>
    </div>
  )
}
