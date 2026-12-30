// Opens by itself, but never over the lock: the page of a link that arrives while the app runs, such
// as from a message or a widget, and the questions of Android.
import { router, type Href } from 'expo-router';

import { Gate } from './lib/gate.ts';
import { isLocked } from './locking.ts';
import { kept } from './ui/kept.ts';

/** Behind the lock at the start there are no pages yet. */
let hasPages = false;
const isOpen = () => hasPages && !isLocked();
const gate = new Gate(isOpen);

/** The list of machines lies below the page, whatever was open before. */
export function openPage(page: string): void {
  kept.linked();
  gate.pass('page', () => {
    router.dismissTo('/');
    if (page !== '/') router.push(page as Href);
  });
}

/** Above what is open, once the app is unlocked. False when it is not locked: then the router does it. */
export function openLater(page: string): boolean {
  kept.linked();
  if (isOpen()) return false;
  gate.pass('page', () => router.push(page as Href));
  return true;
}

/** For a question of Android that nobody has just tapped for. */
export function askWhenOpen(ask: () => void): void {
  gate.pass('question', ask);
}

export function pagesAreThere(): () => void {
  hasPages = true;
  gate.look();
  return () => {
    hasPages = false;
  };
}

export const unlocked = () => gate.look();
