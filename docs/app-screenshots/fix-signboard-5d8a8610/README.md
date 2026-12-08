# signboard boolean-prefs fix at 5d8a8610

before.png — dark-on-dark invisible text: the inverted flag serialized
as <int> broke getBoolean type contract on reload.
fixed.png — WHITE "Long-press to edit" on dark background after the
SharedPreferences boolean serialization fix: the inversion now applies
correctly end-to-end.
