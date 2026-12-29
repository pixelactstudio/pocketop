// The large number on the dark stage above a graph, and what stands beside it.
import type { ReactNode } from 'react';

export const Figure = ({ number, unit, keyed }: { number: string; unit?: string; keyed?: boolean }) => (
  <div className="num">
    <span className="number">{number}</span>
    {unit ? (
      <span className="unit">
        {unit}
        {keyed ? <i className="key" /> : null}
      </span>
    ) : null}
  </div>
);

export const Beside = ({ name, figure, after }: { name: string; figure: string; after: string }) => (
  <div className="beside">
    <div className="quiet">{name}</div>
    <div className="on-line">
      <span className="figure">{figure}</span> <span className="quiet">{after}</span>
    </div>
  </div>
);

export const Head = ({ name, children, beside }: { name: string; children: ReactNode; beside?: ReactNode }) => (
  <div className="headline">
    <div className="main-figure">
      <h2 className="what">{name}</h2>
      {children}
    </div>
    {beside}
  </div>
);

/** A few numbers beside each other, such as the average and the peak of a graph. */
export const Figures = ({ figures }: { figures: readonly { name: string; value: string; unit?: string }[] }) => (
  <dl className="figures">
    {figures.map(({ name, value, unit }) => (
      <div key={name}>
        <dt>{name}</dt>
        <dd>
          <b>{value}</b>
          {unit ? <span>{unit}</span> : null}
        </dd>
      </div>
    ))}
  </dl>
);
