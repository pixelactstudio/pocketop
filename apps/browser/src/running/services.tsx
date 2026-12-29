// Placeholder: this screen is built here.
import { useScreen } from '../context.ts';
import { ListDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import './running.css';

export default function Services() {
  const { machine } = useScreen();
  return (
    <ListDetail back={{ to: '/machines/$id/running/services', params: { id: machine.id } }}>
      <div className="page">
        <Section title="Services" />
      </div>
    </ListDetail>
  );
}
