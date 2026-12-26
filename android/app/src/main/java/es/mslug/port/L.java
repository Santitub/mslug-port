package es.mslug.port;

import android.content.res.Resources;

/**
 * Texts of the app in Spanish or English (like {@code mslug_core::lang}). Each
 * text carries both languages where it is used; the chosen one is the system's
 * or that of the settings.
 */
final class L {
    private static boolean english;

    private L() {}

    /** Text in the current language. */
    static String t(String es, String en) {
        return english ? en : es;
    }

    /** Sets the language of the settings (also in the native library). */
    static void apply(Prefs p) {
        switch (p.lang()) {
            case "es": english = false; break;
            case "en": english = true; break;
            default: {
                // Spanish for the languages of Spain and Latin America.
                String l = Resources.getSystem().getConfiguration().getLocales().get(0).getLanguage();
                english = !java.util.Arrays.asList("es", "ca", "gl", "eu", "ast").contains(l);
            }
        }
        Native.setLang(english);
    }

    static boolean english() {
        return english;
    }
}
