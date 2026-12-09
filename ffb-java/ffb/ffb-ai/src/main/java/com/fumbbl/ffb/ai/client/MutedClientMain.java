package com.fumbbl.ffb.ai.client;

import com.fumbbl.ffb.CommonProperty;
import com.fumbbl.ffb.IClientPropertyValue;
import com.fumbbl.ffb.client.ClientParameters;
import com.fumbbl.ffb.client.FantasyFootballClientAwt;

import java.io.IOException;

/**
 * The real Swing client (FantasyFootballClientAwt.main) with its sound setting reading "off",
 * whatever client.ini or the server's user settings say. For runs nobody is listening to
 * (tests, smoke runs); recordings and a person's own games use the plain client.
 */
public class MutedClientMain extends FantasyFootballClientAwt {

	public MutedClientMain(ClientParameters parameters) throws IOException {
		super(parameters);
	}

	@Override
	public String getProperty(CommonProperty property) {
		if (property == CommonProperty.SETTING_SOUND_MODE) {
			return IClientPropertyValue.SETTING_SOUND_OFF;
		}
		return super.getProperty(property);
	}

	@Override
	public String getProperty(String pProperty) {
		if (CommonProperty.SETTING_SOUND_MODE.getKey().equals(pProperty)) {
			return IClientPropertyValue.SETTING_SOUND_OFF;
		}
		return super.getProperty(pProperty);
	}

	public static void main(String[] args) {
		try {
			ClientParameters parameters = ClientParameters.createValidParams(args);
			if (parameters == null) {
				System.out.println(ClientParameters.USAGE);
				return;
			}
			MutedClientMain client = new MutedClientMain(parameters);
			client.showUserInterface();
		} catch (Exception all) {
			all.printStackTrace(System.err);
		}
	}
}
