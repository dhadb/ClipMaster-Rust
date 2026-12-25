import React, { lazy, Suspense } from 'react'
import ReactDOM from 'react-dom/client'
import App from './App'
import ErrorBoundary from './components/ErrorBoundary'
import './styles/globals.css'

// eslint-disable-next-line react-refresh/only-export-components
const ScreenCaptureOverlay = lazy(() => import('./components/ScreenCaptureOverlay'))
// eslint-disable-next-line react-refresh/only-export-components
const PinnedCardWindow = lazy(() => import('./components/PinnedCardWindow'))

const params =
  typeof window !== 'undefined'
    ? new URLSearchParams(window.location.search)
    : new URLSearchParams()
const isCaptureWindow = params.get('window') === 'capture'
const isPinWindow = Boolean(params.get('pin'))

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <ErrorBoundary>
      {isCaptureWindow ? (
        <Suspense fallback={null}>
          <ScreenCaptureOverlay />
        </Suspense>
      ) : isPinWindow ? (
        <Suspense fallback={null}>
          <PinnedCardWindow />
        </Suspense>
      ) : (
        <App />
      )}
    </ErrorBoundary>
  </React.StrictMode>,
)
