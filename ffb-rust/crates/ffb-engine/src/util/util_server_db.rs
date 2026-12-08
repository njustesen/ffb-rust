/// 1:1 translation of `com.fumbbl.ffb.server.util.UtilServerDb`: the two dice-roll encoders the
/// database layer uses (a roll of one to three dice packed into one decimal int and back).
///
/// The earlier file carried six invented DB methods with `todo!()` bodies that have no Java
/// counterpart and no caller (R4.6); the server's DB layer is `ffb-server/src/db`.
pub struct UtilServerDb;

impl UtilServerDb {
    /// Java `convertRollToInt(int[] pRoll)`: one die as is, two as tens + units, three as
    /// hundreds + tens + units; null or any other length is 0.
    pub fn convert_roll_to_int(p_roll: Option<&[i32]>) -> i32 {
        let mut converted_roll = 0;
        if let Some(roll) = p_roll {
            if roll.len() == 1 {
                converted_roll = roll[0];
            }
            if roll.len() == 2 {
                converted_roll = (roll[0] * 10) + roll[1];
            }
            if roll.len() == 3 {
                converted_roll = (roll[0] * 100) + (roll[1] * 10) + roll[2];
            }
        }
        converted_roll
    }

    /// Java `convertIntToRoll(int pInt)`: >= 100 three dice, >= 10 two, > 0 one, else null.
    pub fn convert_int_to_roll(p_int: i32) -> Option<Vec<i32>> {
        if p_int >= 100 {
            Some(vec![p_int / 100, (p_int % 100) / 10, (p_int % 100) % 10])
        } else if p_int >= 10 {
            Some(vec![p_int / 10, p_int % 10])
        } else if p_int > 0 {
            Some(vec![p_int])
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UtilServerDb.java :9-23.
    #[test]
    fn a_roll_packs_into_one_decimal_int() {
        assert_eq!(UtilServerDb::convert_roll_to_int(Some(&[4])), 4);
        assert_eq!(UtilServerDb::convert_roll_to_int(Some(&[3, 5])), 35);
        assert_eq!(UtilServerDb::convert_roll_to_int(Some(&[1, 6, 2])), 162);
        assert_eq!(UtilServerDb::convert_roll_to_int(Some(&[1, 2, 3, 4])), 0, "other lengths are 0");
        assert_eq!(UtilServerDb::convert_roll_to_int(Some(&[])), 0);
        assert_eq!(UtilServerDb::convert_roll_to_int(None), 0);
    }

    /// UtilServerDb.java :25-43.
    #[test]
    fn an_int_unpacks_into_dice() {
        assert_eq!(UtilServerDb::convert_int_to_roll(162), Some(vec![1, 6, 2]));
        assert_eq!(UtilServerDb::convert_int_to_roll(35), Some(vec![3, 5]));
        assert_eq!(UtilServerDb::convert_int_to_roll(4), Some(vec![4]));
        assert_eq!(UtilServerDb::convert_int_to_roll(0), None);
        assert_eq!(UtilServerDb::convert_int_to_roll(-3), None);
    }
}
