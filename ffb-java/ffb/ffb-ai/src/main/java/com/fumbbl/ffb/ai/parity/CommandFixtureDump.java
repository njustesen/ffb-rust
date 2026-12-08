package com.fumbbl.ffb.ai.parity;

import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.net.NetCommand;
import com.fumbbl.ffb.net.NetCommandId;

import java.io.FileOutputStream;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Type;
import java.nio.charset.StandardCharsets;
import java.util.Collection;
import java.util.Map;

/**
 * FINISH_BACKLOG R5.1b: Java's own JSON for every net command Java can create
 * ({@link NetCommandId#createNetCommand()}), the internal ones left out (never on the wire).
 * Each command's fields are filled by type (String, numbers, boolean, FieldCoordinate, the
 * first enum constant, one-element arrays and lists of those); other types (Game, Team, ...)
 * stay as the constructor left them. One line per command: the toJsonValue() text, or
 * {"netCommandId": .., "error": ..} when toJsonValue() throws. Harness only; reads nothing.
 *
 * usage: java -cp ffb-ai.jar:classes com.fumbbl.ffb.ai.parity.CommandFixtureDump out.jsonl
 */
public final class CommandFixtureDump {

    private CommandFixtureDump() {}

    public static void main(String[] args) throws Exception {
        try (PrintWriter out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(args[0]), StandardCharsets.UTF_8))) {
            for (NetCommandId id : NetCommandId.values()) {
                if (id.getName().startsWith("internal")) {
                    continue;
                }
                NetCommand command;
                try {
                    command = id.createNetCommand();
                } catch (RuntimeException e) {
                    continue;
                }
                if (command == null) {
                    continue;
                }
                fill(command);
                try {
                    JsonValue json = command.toJsonValue();
                    // Java's own fixed point: decode the filled command into a fresh one and
                    // encode that, so a combination Java never builds (a spectator count that
                    // disagrees with the names, say) comes out as Java itself would re-send it.
                    // A command whose initFrom needs a factory source keeps the first form.
                    try {
                        NetCommand again = id.createNetCommand();
                        again.initFrom(null, json);
                        json = again.toJsonValue();
                    } catch (RuntimeException e) {
                        // first form
                    }
                    out.println(json.toString());
                } catch (RuntimeException e) {
                    out.println("{\"netCommandId\":\"" + id.getName() + "\",\"error\":\"" + e.getClass().getSimpleName() + "\"}");
                }
            }
        }
    }

    private static void fill(Object target) {
        for (Class<?> c = target.getClass(); c != null && c != Object.class; c = c.getSuperclass()) {
            for (Field field : c.getDeclaredFields()) {
                if (Modifier.isStatic(field.getModifiers())) {
                    continue;
                }
                try {
                    field.setAccessible(true);
                    Object current = field.get(target);
                    if (current instanceof Collection) {
                        Object element = sample(elementType(field.getGenericType()));
                        if (element != null && ((Collection<?>) current).isEmpty()) {
                            @SuppressWarnings("unchecked")
                            Collection<Object> collection = (Collection<Object>) current;
                            collection.add(element);
                        }
                        continue;
                    }
                    if (current == null && field.getType() == Map.class) {
                        // Map<String, String> fields (serverAutomaticPlayerMarkings).
                        Map<String, String> map = new java.util.HashMap<>();
                        map.put("x1", "y1");
                        field.set(target, map);
                        continue;
                    }
                    if (current instanceof Map || Modifier.isFinal(field.getModifiers())) {
                        continue;
                    }
                    if (current == null && (field.getType() == java.util.List.class || field.getType() == Collection.class)) {
                        Object element = sample(elementType(field.getGenericType()));
                        if (element != null) {
                            java.util.List<Object> list = new java.util.ArrayList<>();
                            list.add(element);
                            field.set(target, list);
                        }
                        continue;
                    }
                    Object value = sample(field.getType());
                    if (value != null) {
                        field.set(target, value);
                    }
                } catch (ReflectiveOperationException | RuntimeException e) {
                    // left as the constructor set it
                }
            }
        }
    }

    private static Class<?> elementType(Type type) {
        if (type instanceof ParameterizedType) {
            Type[] arguments = ((ParameterizedType) type).getActualTypeArguments();
            if (arguments.length == 1 && arguments[0] instanceof Class) {
                return (Class<?>) arguments[0];
            }
        }
        return null;
    }

    private static Object sample(Class<?> type) {
        if (type == null) {
            return null;
        }
        if (type == String.class) {
            return "x1";
        }
        if (type == int.class || type == Integer.class) {
            return 3;
        }
        if (type == long.class || type == Long.class) {
            return 7L;
        }
        if (type == boolean.class || type == Boolean.class) {
            return Boolean.TRUE;
        }
        if (type == byte.class || type == Byte.class) {
            return (byte) 1;
        }
        if (type == double.class || type == Double.class) {
            return 0.5d;
        }
        if (type == FieldCoordinate.class) {
            return new FieldCoordinate(4, 5);
        }
        if (type == com.fumbbl.ffb.model.sketch.Sketch.class) {
            return new com.fumbbl.ffb.model.sketch.Sketch(3);
        }
        if (type.isEnum()) {
            Object[] constants = type.getEnumConstants();
            return constants.length > 0 ? constants[0] : null;
        }
        if (type.isArray()) {
            Object element = sample(type.getComponentType());
            if (element == null) {
                return null;
            }
            Object array = Array.newInstance(type.getComponentType(), 1);
            Array.set(array, 0, element);
            return array;
        }
        return null;
    }
}
