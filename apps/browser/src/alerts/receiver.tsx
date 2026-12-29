// Placeholder: this screen is built here.
import { useParams } from '@tanstack/react-router';

import { DetailHead } from '../parts/detail.tsx';
import './alerts.css';

export default function Receiver() {
  const { name } = useParams({ strict: false });
  return <DetailHead title={name!} />;
}
