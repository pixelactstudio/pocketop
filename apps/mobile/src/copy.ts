import phone from '../modules/pocketop-phone/index.ts';

/** Puts a text where the person can paste it. */
export const copy = (text: string): Promise<void> => phone.copy(text);
