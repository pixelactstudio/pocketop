// A machine that was removed from this page. It is gone from the list, so the frame of a machine
// says what is left to do, in place of a page that there is no machine for.
import { Link } from '@tanstack/react-router';
import { createContext } from 'react';

import { Command } from '../parts/states.tsx';
import { Head } from './head.tsx';
import './machines.css';

/** `who` is null when the machine holds no key of this browser that works. */
export type Removed = { id: string; name: string; who: string | null };

export const RemovedContext = createContext<(removed: Removed) => void>(() => {});

export function Gone({ name, who }: Removed) {
  return (
    <div className="machines-wrap">
      <Head title={`${name} was removed`} />
      <div className="sheet machines-one" role="status">
        <p>This page has forgotten it.</p>
        {who ? (
          <>
            <p>
              {name} still lets the key of this browser in until you revoke it there. Run on {name}:
            </p>
            <Command text={`pocketop devices revoke ${who}`} />
          </>
        ) : null}
        <Link to="/" className="button">
          Back to the machines
        </Link>
      </div>
    </div>
  );
}
