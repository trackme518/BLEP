package blep;

/** Thrown when a BLE operation fails. */
public class BlepException extends RuntimeException {
    private static final long serialVersionUID = 1L;

    public static final int UNKNOWN = 0;
    public static final int NOT_FOUND = 1;
    public static final int NOT_CONNECTED = 2;
    public static final int NOT_SUPPORTED = 3;
    public static final int TIMEOUT = 4;
    public static final int INVALID_ARGUMENT = 5;
    public static final int PERMISSION_DENIED = 6;
    public static final int ADAPTER_UNAVAILABLE = 7;
    public static final int OPERATION_FAILED = 8;
    public static final int NOT_INITIALIZED = 9;

    private final int code;

    public BlepException(String message) {
        super(clean(message));
        this.code = codeOf(message);
    }

    public BlepException(int code, String message) {
        super(message);
        this.code = code;
    }

    /** Machine-readable error code, one of the constants on this class. */
    public int code() {
        return code;
    }

    private static String clean(String message) {
        if (message == null) {
            return "unknown BLEP error";
        }
        int colon = message.indexOf(':');
        if (colon > 0 && colon <= 2) {
            String prefix = message.substring(0, colon);
            if (prefix.chars().allMatch(Character::isDigit)) {
                return message.substring(colon + 1);
            }
        }
        return message;
    }

    private static int codeOf(String message) {
        if (message == null) {
            return UNKNOWN;
        }
        int colon = message.indexOf(':');
        if (colon > 0 && colon <= 2) {
            try {
                return Integer.parseInt(message.substring(0, colon));
            } catch (NumberFormatException ignored) {
                return UNKNOWN;
            }
        }
        return UNKNOWN;
    }
}
