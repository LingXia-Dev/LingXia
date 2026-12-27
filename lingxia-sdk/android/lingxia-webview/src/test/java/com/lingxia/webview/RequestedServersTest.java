package com.lingxia.webview;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;

@RunWith(RobolectricTestRunner.class)
public final class RequestedServersTest {
    private final RequestedServers servers = new RequestedServers();

    @Test
    public void it_keeps_servers_and_neither_paths_nor_passwords() {
        servers.request("https://me:pw@a.test:8443/secret?code=1", true);
        servers.request("http://img.test/1.png", false);
        servers.request("http://img.test/2.png", false);
        servers.request("data:text/plain,x", false);
        assertArrayEquals(
                new String[] {"https://a.test:8443", "http://img.test"}, servers.all());
    }

    @Test
    public void a_new_page_begins_anew_and_loads_until_it_is_there() {
        servers.request("https://a.test/", true);
        servers.loaded();
        assertNull(servers.loading());
        servers.request("http://b.test/", true);
        servers.request("https://c.test/x", true);
        assertEquals("a redirect goes on", "https://c.test/x", servers.loading());
        assertArrayEquals(new String[] {"https://c.test"}, servers.all());
    }
}
