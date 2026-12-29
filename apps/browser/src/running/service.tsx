// Placeholder: this screen is built here.
import { useParams } from '@tanstack/react-router';

import { DetailHead } from '../parts/detail.tsx';
import './running.css';

export default function Service() {
  const { name } = useParams({ strict: false });
  return <DetailHead title={name!} />;
}
