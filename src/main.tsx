import { createRoot } from 'react-dom/client';
import App from './App.tsx';
import { ErrorBoundary } from './components/ErrorBoundary.tsx';
import './index.css';
import { initTheme } from './utils/theme';
import { showUpdatePrompt } from './utils/updatePrompt';
import { registerSW } from 'virtual:pwa-register';

initTheme();

// Register service worker immediately for PWA / WebAPK installability.
// A new version waits until the user presses "Cập nhật", so typed input is never lost by surprise.
const updateSW = registerSW({
  immediate: true,
  onNeedRefresh() {
    showUpdatePrompt(() => updateSW(true));
  },
  onOfflineReady() {
    console.log('K02 Mobile ready to work offline');
  },
});

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <App />
  </ErrorBoundary>
);

// Keep the HTML splash on Android and web. Only one visible logo.
const splash = document.getElementById('k02-startup-splash');
if (splash) {
  const HOLD_MS = 500;
  const FADE_MS = 300;
  window.setTimeout(() => {
    splash.style.transition = `opacity ${FADE_MS}ms ease`;
    splash.style.opacity = '0';
    window.setTimeout(() => splash.remove(), FADE_MS);
  }, HOLD_MS);
}
