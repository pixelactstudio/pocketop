// Placeholder: this screen is built here.
import { useScreen } from '../context.ts';
import { ListDetail } from '../parts/detail.tsx';
import { Section } from '../parts/page.tsx';
import './details.css';

export default function Disks() {
  const { machine } = useScreen();
  return (
    <ListDetail back={{ to: '/machines/$id/disks', params: { id: machine.id } }}>
      <div className="page">
        <Section title="Disks" />
      </div>
    </ListDetail>
  );
}
