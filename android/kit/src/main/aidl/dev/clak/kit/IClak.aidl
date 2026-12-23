package dev.clak.kit;

import android.os.IBinder;
import android.os.ParcelFileDescriptor;

/** What Clak's bound service offers to the other apps. */
interface IClak {
    /**
     * A connection to the hub, on which docs/protocol.md is spoken, without the token: Clak
     * reads from the system who is calling. `app` lives as long as the app wants the
     * connection. Fails if the hub isn't running.
     */
    ParcelFileDescriptor connect(IBinder app);

    /** The connection of `app` is over: Clak lets go of the app's process. */
    void release(IBinder app);
}
