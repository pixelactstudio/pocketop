// Placeholder: this screen is built here.
import { useParams } from '@tanstack/react-router';

import { DetailHead } from '../parts/detail.tsx';
import './details.css';

export default function Disk() {
  const { mount } = useParams({ strict: false });
  return <DetailHead title={mount!} />;
}
