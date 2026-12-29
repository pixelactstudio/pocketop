// Placeholder: this screen is built here.
import { useParams } from '@tanstack/react-router';

import { DetailHead } from '../parts/detail.tsx';

export default function Rule() {
  const { name } = useParams({ strict: false });
  return <DetailHead title={name!} />;
}
