/** Where sessions, notices and locks live. Every instance of an application must see the same one. */
export interface SsoStore {
    get(key: string): Promise<string | null>;
    set(key: string, value: string, ttlSeconds: number): Promise<void>;
    /** Sets the value only when the key holds none, atomically. */
    add(key: string, value: string, ttlSeconds: number): Promise<boolean>;
    delete(key: string): Promise<void>;
    /** Deletes the key only while it still holds this value. */
    deleteIf(key: string, value: string): Promise<void>;
    close(): Promise<void>;
}
