import React from 'react';
import ReactDOM from 'react-dom/client';
import './google-sans-code.css';
import './noto-sans-thai.css';
import './index.css';
import { App } from './App';
import { AppErrorBoundary } from './components/AppErrorBoundary';

ReactDOM.createRoot(document.getElementById('app')!).render(
  <React.StrictMode>
    <AppErrorBoundary>
      <App />
    </AppErrorBoundary>
  </React.StrictMode>
);
