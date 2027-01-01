// The pictures of what is new, one file for each. They belong to the newest entry of lib/news.ts and
// go with it: the first change after a release deletes the old ones. Nothing else in the app uses them.
import { Fans } from './fans.tsx';

/** Named like their files. `label` is for TalkBack. */
export const PICTURES = {
  fans: { Picture: Fans, label: 'A picture of how fast a fan turned during a day, with its loudest moment' },
};
