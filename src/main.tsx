import React from 'react';
import './styles/features';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { MotionProvider } from './design-system/motion/MotionProvider';
import './styles.css';
createRoot(document.getElementById('root')!).render(<React.StrictMode><MotionProvider><App /></MotionProvider></React.StrictMode>);
