// What is new, with pictures. Opens once by itself after an update, and from the list in the settings.
import { useLocalSearchParams, useRouter } from 'expo-router';

import { NEWS, slidesOf } from '@/lib/news';
import { Carousel } from '@/ui/carousel';
import { PICTURES } from '@/ui/news';

export default function News() {
  const router = useRouter();
  const { at } = useLocalSearchParams<{ at?: string }>();
  const shown = slidesOf(NEWS[0]!);
  const slides = shown.map(({ title, second, picture }) => {
    const { Picture, label } = PICTURES[picture];
    return { title: `${title}.`, text: `${second}.`, picture: <Picture />, label };
  });
  const close = () => router.back();
  // What has no picture is in the list. Who came from there has seen it.
  const more = at === undefined && NEWS[0]!.items.length > shown.length;
  return (
    <Carousel
      slides={slides}
      first={Math.max(0, shown.findIndex(({ picture }) => picture === at))}
      next="Next"
      action={more ? { label: 'What else is new', onPress: () => router.replace('/settings/news') } : { label: 'Got it', onPress: close }}
      onClose={close}
    />
  );
}
