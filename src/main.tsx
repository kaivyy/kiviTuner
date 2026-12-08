import React, { Suspense, lazy } from 'react';
import ReactDOM from 'react-dom/client';
import { getDesktopWindowCornerClass } from './hooks/useDesktopWindowFrame';
import { isDesktopApp } from './lib/tauriRuntime';
import { getStandaloneTabParams, getStandaloneWindowId } from './lib/windowControlsBridge';
import './styles/fonts.css';
import './styles/globals.css';

const App = lazy(() => import('./App'));
const StandaloneWindowHost = lazy(() =>
  import('./components/layout/StandaloneWindowHost').then((m) => ({
    default: m.StandaloneWindowHost,
  }))
);

const rootElement = document.getElementById('root');
if (!rootElement) {
  throw new Error('Failed to find the root element');
}

const standaloneTool = getStandaloneWindowId();
const standaloneTab = getStandaloneTabParams();
const desktopApp = isDesktopApp();
if (desktopApp && typeof document !== 'undefined') {
  document.documentElement.dataset.kiviDesktop = 'true';
}
const fallbackSurface = standaloneTool || standaloneTab ? 'bg-kiviSurface' : 'bg-kiviBg';
const fallbackCorners = getDesktopWindowCornerClass(desktopApp);

ReactDOM.createRoot(rootElement).render(
  <React.StrictMode>
    <Suspense
      fallback={
        <div
          className={`flex h-screen w-screen items-center justify-center overflow-hidden ${fallbackSurface} font-sans text-xs text-kiviMuted ${fallbackCorners}`}
        >
          Loading kiviTuner...
        </div>
      }
    >
      {standaloneTab ? (
        <StandaloneWindowHost tabParams={standaloneTab} />
      ) : standaloneTool ? (
        <StandaloneWindowHost toolId={standaloneTool} />
      ) : (
        <App />
      )}
    </Suspense>
  </React.StrictMode>
);
