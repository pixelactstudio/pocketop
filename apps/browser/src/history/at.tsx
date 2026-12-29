// Placeholder: this screen is built here.
import { dateAndYear, clock } from '@pocketop/client/format.ts';
import { useParams } from '@tanstack/react-router';

import { PageHead } from '../parts/page.tsx';
import './history.css';

export default function At() {
  const time = Number(useParams({ strict: false }).time);
  return (
    <div className="sheet page">
      <PageHead title="What ran" second={Number.isFinite(time) ? `${dateAndYear(time)} at ${clock(time)}` : undefined} />
    </div>
  );
}
