// Placeholder: this screen is built here.
import { useParams } from '@tanstack/react-router';

import { DetailHead } from '../parts/detail.tsx';
import './running.css';

export default function ProcessPage() {
  const { pid } = useParams({ strict: false });
  return <DetailHead title={pid!} />;
}
