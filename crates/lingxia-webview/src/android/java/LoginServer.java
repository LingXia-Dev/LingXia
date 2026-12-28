package com.lingxia.webview;

import org.json.JSONException;
import org.json.JSONObject;

/** Who asks for a user name and a password, as the runtime tells it. */
final class LoginServer {
    final String name;
    /** It is not the server of the page. */
    final boolean elsewhere;
    /** The password would go over plain http. */
    final boolean unprotected;

    LoginServer(String json) throws JSONException {
        JSONObject server = new JSONObject(json);
        name = server.getString("name");
        elsewhere = server.getBoolean("elsewhere");
        unprotected = server.getBoolean("unprotected");
    }
}
