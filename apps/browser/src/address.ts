// Names of things, such as a service or a mount, can hold any character and still be part of an
// address. The router encodes them. What is left are the names that would mean another address.

/** `.` and `..` would be steps in the path, and `new` is the page that makes one. */
export const toAddress = (name: string): string => name.replace(/^(\.\.?$|new$|~)/, '~$1');

export const fromAddress = (part: string): string => part.replace(/^~/, '');

/** For `params` of a route with one name in it. */
export function named<K extends string>(key: K) {
  return {
    parse: (params: Record<K, string>) => ({ [key]: fromAddress(params[key]) }) as Record<K, string>,
    stringify: (params: Record<K, string>) => ({ [key]: toAddress(params[key]) }) as Record<K, string>,
  };
}
