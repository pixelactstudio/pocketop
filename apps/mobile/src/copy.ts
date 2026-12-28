import phone from '../modules/pocketop-phone/index.ts';

/** Puts a text where the person can paste it. One that may hold a password is `hidden` in the preview of Android. */
export const copy = (text: string, hidden = false): Promise<void> => phone.copy(text, hidden);
