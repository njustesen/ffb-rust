package com.fumbbl.ffb.ai.replay;

import com.fumbbl.ffb.client.ClientParameters;
import com.fumbbl.ffb.client.ClientReplayer;
import com.fumbbl.ffb.client.FantasyFootballClientAwt;
import com.fumbbl.ffb.client.dialog.DialogReplayModeChoice;

import javax.swing.AbstractButton;
import javax.swing.JFrame;
import javax.swing.SwingUtilities;
import java.awt.Component;
import java.awt.Container;
import java.awt.Graphics2D;
import java.awt.Window;
import java.awt.image.BufferedImage;
import java.awt.image.DataBufferByte;
import java.io.File;
import java.io.OutputStream;

/**
 * Plays a replay in the unmodified client and records it as a video, with no human input.
 *
 * <pre>
 *   java -cp ... com.fumbbl.ffb.ai.replay.ReplayVideo -out game.mp4 [-server localhost] [-port 22227]
 *        [-gameId 1] [-fps 10] [-speed 1] [-ffmpeg ffmpeg] [-maxMinutes 60]
 * </pre>
 *
 * Starts the real client in replay mode, answers its "Choose Replay Mode" dialog (Solo) by
 * pressing the dialog's own OK button, presses play, and until the replay has run to its end
 * paints the client window into an image {@code fps} times a second and pipes the frames to
 * ffmpeg. The window is painted by Swing itself, not grabbed from the screen, so it may be
 * covered by other windows while recording. {@code -speed} is the client's own replay speed
 * (0 = 800 ms per step, 1 = 400 ms, the default, with animations; 2 = 200 ms, ...).
 */
public class ReplayVideo {

	public static void main(String[] args) throws Exception {
		// the client's Swing threads keep the JVM alive: a failure here must still end the process
		Thread.currentThread().setUncaughtExceptionHandler((thread, error) -> {
			error.printStackTrace();
			fail(String.valueOf(error));
		});
		String out = "replay.mp4", server = "localhost", ffmpeg = "ffmpeg", gameId = "1";
		int port = 22227, fps = 10, speed = 1, maxMinutes = 60;
		for (int i = 0; i < args.length; i++) {
			switch (args[i]) {
				case "-out": out = args[++i]; break;
				case "-server": server = args[++i]; break;
				case "-port": port = Integer.parseInt(args[++i]); break;
				case "-gameId": gameId = args[++i]; break;
				case "-fps": fps = Integer.parseInt(args[++i]); break;
				case "-speed": speed = Integer.parseInt(args[++i]); break;
				case "-ffmpeg": ffmpeg = args[++i]; break;
				case "-maxMinutes": maxMinutes = Integer.parseInt(args[++i]); break;
				default: System.err.println("Unknown argument: " + args[i]); System.exit(2);
			}
		}
		ClientParameters parameters = ClientParameters.createValidParams(new String[]{
			"-replay", "-coach", "viewer", "-server", server, "-port", String.valueOf(port), "-gameId", gameId});
		FantasyFootballClientAwt client = new FantasyFootballClientAwt(parameters);
		JFrame frame = client.getUserInterface();
		// showUserInterface() without its About dialog (which waits for a click before connecting)
		SwingUtilities.invokeAndWait(() -> frame.setVisible(true));
		// the client's sounds are written to <out>.sounds instead of played, to be mixed into the video
		SoundLog sounds = new SoundLog(client, new File(out).getAbsolutePath() + ".sounds", fps);
		java.lang.reflect.Field engine = com.fumbbl.ffb.client.UserInterface.class.getDeclaredField("fSoundEngine");
		engine.setAccessible(true);
		engine.set(client.getUserInterface(), sounds);
		client.setProperty(com.fumbbl.ffb.CommonProperty.SETTING_SOUND_MODE,
			com.fumbbl.ffb.IClientPropertyValue.SETTING_SOUND_ON);
		client.startClient();
		long deadline = System.currentTimeMillis() + maxMinutes * 60_000L;

		// 1. the replay is loaded when the client asks how to view it: press that dialog's OK
		int polls = 0;
		while (!pressOk()) {
			if (System.currentTimeMillis() > deadline) {
				fail("the replay did not load");
			}
			if (++polls % 20 == 0) {
				StringBuilder frames = new StringBuilder();
				SwingUtilities.invokeAndWait(() -> {
					for (Window window : Window.getWindows()) {
						describe(window, frames);
					}
				});
				System.err.println("waiting for the replay mode dialog; internal frames: " + frames
					+ " state=" + client.getClientState().getClass().getSimpleName());
			}
			Thread.sleep(250);
		}
		Thread.sleep(1500);

		// 2. play
		ClientReplayer replayer = client.getReplayer();
		final int finalSpeed = speed;
		SwingUtilities.invokeAndWait(() -> {
			replayer.play(true);
			for (int s = 1; s < finalSpeed; s++) {
				replayer.increaseReplaySpeed();
			}
			if (finalSpeed < 1) {
				replayer.decreaseReplaySpeed();
			}
		});
		if (!replayer.isRunning()) {
			fail("the replay did not start (no control of the replay?)");
		}

		// 3. record until the replayer stops at the last command
		int width = frame.getRootPane().getWidth() & ~1, height = frame.getRootPane().getHeight() & ~1;
		Process encoder = new ProcessBuilder(ffmpeg, "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgr24",
			"-s", width + "x" + height, "-r", String.valueOf(fps), "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p",
			"-crf", "23", new File(out).getAbsolutePath())
			.redirectErrorStream(true).redirectOutput(ProcessBuilder.Redirect.INHERIT).start();
		OutputStream video = encoder.getOutputStream();
		// one line per frame: the replay position (commands applied so far), for overlays made later
		java.lang.reflect.Field position = ClientReplayer.class.getDeclaredField("fLastReplayPosition");
		position.setAccessible(true);
		java.io.PrintWriter positions = new java.io.PrintWriter(new File(out).getAbsolutePath() + ".frames");
		BufferedImage image = new BufferedImage(width, height, BufferedImage.TYPE_3BYTE_BGR);
		byte[] pixels = ((DataBufferByte) image.getRaster().getDataBuffer()).getData();
		long frameMillis = 1000L / fps, next = System.currentTimeMillis();
		int frames = 0, tail = 2 * fps;                    // two seconds of the final position
		while (tail > 0 && System.currentTimeMillis() < deadline) {
			SwingUtilities.invokeAndWait(() -> {
				Graphics2D g = image.createGraphics();
				frame.getRootPane().paint(g);
				g.dispose();
			});
			video.write(pixels);
			positions.println(position.getInt(replayer));
			frames++;
			sounds.frame(frames);
			if (!replayer.isRunning()) {
				tail--;
			}
			next += frameMillis;
			long wait = next - System.currentTimeMillis();
			if (wait > 0) {
				Thread.sleep(wait);
			}
		}
		video.close();
		positions.close();
		sounds.close();
		int code = encoder.waitFor();
		System.out.println("REPLAY_VIDEO " + new File(out).getAbsolutePath() + " frames=" + frames + " size=" + width + "x"
			+ height + " fps=" + fps + " ffmpeg=" + code);
		System.exit(code);
	}

	/**
	 * Stands in for the client's sound engine: every sound the client would play is written as one
	 * line "seconds into the video, sound id, sound file" and nothing is played.
	 */
	private static class SoundLog extends com.fumbbl.ffb.client.sound.SoundEngine {
		private final java.io.PrintWriter log;
		private final java.util.Map<?, ?> keys;
		private final int fps;
		private volatile int frames;
		private volatile long frameTime;

		SoundLog(FantasyFootballClientAwt client, String path, int fps) throws Exception {
			super(client);
			this.fps = fps;
			log = new java.io.PrintWriter(path);
			java.lang.reflect.Field field = com.fumbbl.ffb.client.sound.SoundEngine.class.getDeclaredField("_SOUND_PROPERTY_KEYS");
			field.setAccessible(true);
			keys = (java.util.Map<?, ?>) field.get(null);
		}

		void frame(int written) {
			frames = written;
			frameTime = System.currentTimeMillis();
		}

		void close() {
			synchronized (log) {
				log.close();
			}
		}

		@Override
		public void init() {
		}

		@Override
		public void setVolume(int volume) {
		}

		@Override
		public void playSound(com.fumbbl.ffb.SoundId sound) {
			Object key = keys.get(sound);
			if (key == null || frames == 0) {
				return;
			}
			double seconds = (frames - 1) / (double) fps + Math.min(1.0 / fps, (System.currentTimeMillis() - frameTime) / 1000.0);
			synchronized (log) {
				log.println(String.format(java.util.Locale.ROOT, "%.3f\t%s\t%s", seconds, sound.getName(),
					getClient().getProperty(key + com.fumbbl.ffb.client.sound.ISoundProperty.FILE_SUFFIX)));
				log.flush();
			}
		}
	}

	private static void fail(String message) {
		System.out.println("REPLAY_VIDEO error: " + message);
		System.exit(1);
	}

	/** Presses OK on the showing "Choose Replay Mode" dialog (Solo is preselected). */
	private static boolean pressOk() throws Exception {
		final boolean[] pressed = {false};
		SwingUtilities.invokeAndWait(() -> {
			for (Window window : Window.getWindows()) {
				DialogReplayModeChoice dialog = find(window);
				if (dialog != null && dialog.isShowing()) {
					AbstractButton ok = findOk(dialog);
					if (ok != null && ok.isEnabled()) {
						ok.doClick();
						pressed[0] = true;
						return;
					}
				}
			}
		});
		return pressed[0];
	}

	private static void describe(Component component, StringBuilder out) {
		if (component instanceof javax.swing.JInternalFrame) {
			out.append(component.getClass().getSimpleName()).append(component.isShowing() ? "(showing) " : "(hidden) ");
		}
		if (component instanceof Container) {
			for (Component child : ((Container) component).getComponents()) {
				describe(child, out);
			}
		}
	}

	private static DialogReplayModeChoice find(Component component) {
		if (component instanceof DialogReplayModeChoice) {
			return (DialogReplayModeChoice) component;
		}
		if (component instanceof Container) {
			for (Component child : ((Container) component).getComponents()) {
				DialogReplayModeChoice found = find(child);
				if (found != null) {
					return found;
				}
			}
		}
		return null;
	}

	private static AbstractButton findOk(Component component) {
		if (component instanceof AbstractButton && "OK".equals(((AbstractButton) component).getText())) {
			return (AbstractButton) component;
		}
		if (component instanceof Container) {
			for (Component child : ((Container) component).getComponents()) {
				AbstractButton found = findOk(child);
				if (found != null) {
					return found;
				}
			}
		}
		return null;
	}
}
