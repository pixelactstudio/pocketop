// First, as it takes the code of a login link out of the address.
import './login.ts';
// Before every other stylesheet: it sets the order of the layers, and a part that loads with the
// first page would set another one.
import './style.css';

import { Component, type ReactNode, StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './app.tsx';
import { Bare, Broken } from './pages.tsx';

class Caught extends Component<{ children: ReactNode }, { isBroken: boolean }> {
  state = { isBroken: false };
  static getDerivedStateFromError = () => ({ isBroken: true });
  render() {
    return this.state.isBroken ? (
      <Bare>
        <Broken />
      </Bare>
    ) : (
      this.props.children
    );
  }
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <svg className="defs" width="0" height="0" aria-hidden="true">
      <defs>
        {[100, 260].map((height) => (
          <linearGradient key={height} id={`fade${height}`} x1="0" y1="0" x2="0" y2={height} gradientUnits="userSpaceOnUse">
            <stop offset="0" className="from" />
            <stop offset="1" className="to" />
          </linearGradient>
        ))}
        <linearGradient id="fade-charging" x1="0" y1="0" x2="0" y2="200" gradientUnits="userSpaceOnUse">
          <stop offset="0" className="from charging" />
          <stop offset="1" className="to charging" />
        </linearGradient>
      </defs>
    </svg>
    <Caught>
      <App />
    </Caught>
  </StrictMode>,
);
