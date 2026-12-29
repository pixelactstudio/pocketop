// Placeholder: this screen is built here.
import { useScreen } from '../context.ts';
import { ListDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import './alerts.css';

export default function Rules() {
  const { machine } = useScreen();
  return (
    <ListDetail back={{ to: '/machines/$id/alerts/rules', params: { id: machine.id } }}>
      <div className="page">
        <Section title="Alert rules" />
      </div>
    </ListDetail>
  );
}
