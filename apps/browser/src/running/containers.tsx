// Placeholder: this screen is built here.
import { useScreen } from '../context.ts';
import { ListDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import './running.css';

export default function Containers() {
  const { machine } = useScreen();
  return (
    <ListDetail back={{ to: '/machines/$id/running/containers', params: { id: machine.id } }}>
      <div className="page">
        <Section title="Containers" />
      </div>
    </ListDetail>
  );
}
