import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import App from './App';
import './styles/globals.css';
import './styles/fonts.css';

declare global {
  interface Window {
    __vcErrors?: string[];
  }
}

const errors: string[] = [];
window.__vcErrors = errors;
window.addEventListener('error', event => {
  errors.push(String(event.message || 'error'));
});
window.addEventListener('unhandledrejection', event => {
  errors.push('rejection: ' + String(event.reason));
});

const root = document.getElementById('root');
if (!root) throw new Error('нет #root: index.html повреждён');

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>
);

/* Диагностика для скриншотов: /?diag кладёт состояние в <pre id="vc-diag">. */
if (new URLSearchParams(window.location.search).has('diag')) {
  window.setTimeout(() => {
    const shell = document.querySelector('.v2') as HTMLElement | null;
    let textNodes = 0;
    document.querySelectorAll<HTMLElement>('body *').forEach(el => {
      if (el.closest('script,style,#vc-diag')) return;
      const own = Array.from(el.childNodes).some(
        n => n.nodeType === Node.TEXT_NODE && (n.textContent || '').trim().length > 0
      );
      if (own) textNodes += 1;
    });
    const pre = document.createElement('pre');
    pre.id = 'vc-diag';
    pre.style.cssText = 'position:fixed;left:-9999px;top:0;margin:0';
    pre.textContent = JSON.stringify({
      errors,
      viewport: { w: window.innerWidth, h: window.innerHeight },
      view: shell?.dataset.view ?? null,
      tab: shell?.dataset.tab ?? null,
      textNodes,
    });
    document.body.appendChild(pre);
  }, 1600);
}
