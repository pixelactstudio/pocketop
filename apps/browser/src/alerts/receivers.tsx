// Placeholder: this screen is built here.
import { useScreen } from '../context.ts';
import { ListDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import './alerts.css';

export default function Receivers() {
  const { machine } = useScreen();
  return (
    <ListDetail back={{ to: '/machines/$id/alerts/receivers', params: { id: machine.id } }}>
      <div className="page">
        <Section title="Receivers" />
      </div>
    </ListDetail>
  );
}
